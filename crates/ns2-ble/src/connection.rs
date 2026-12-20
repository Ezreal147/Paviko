use super::*;
#[test]
fn player_one_only_uses_a_steady_first_light() {
    assert_eq!(
        PLAYER_ONE,
        [9, 145, 1, 7, 0, 8, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]
    );
    use GattCharacteristicProperties as P;
    assert_eq!(write_mode(P::Notify), None);
    assert_eq!(
        write_mode(P::WriteWithoutResponse),
        Some(GattWriteOption::WriteWithoutResponse)
    );
    assert_eq!(
        write_mode(P::Write | P::WriteWithoutResponse),
        Some(GattWriteOption::WriteWithResponse)
    );
}
const SERVICE: GUID = GUID::from_u128(0xab7de9be_89fe_49ad_828f_118f09df7fd0);
const INPUT: GUID = GUID::from_u128(0x7492866c_ec3e_4619_8258_32755ffcc0f8);
const COMMAND: GUID = GUID::from_u128(0x649d4ac9_8eb7_4e6c_af44_1ea54fe5f005);
// Switch2BTLink SET_LED_P1. No registration or report-mode commands.
const PLAYER_ONE: [u8; 16] = [0x09, 0x91, 1, 7, 0, 8, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];

fn write_mode(properties: GattCharacteristicProperties) -> Option<GattWriteOption> {
    use GattCharacteristicProperties as P;
    if properties.contains(P::Write) {
        Some(GattWriteOption::WriteWithResponse)
    } else if properties.contains(P::WriteWithoutResponse) {
        Some(GattWriteOption::WriteWithoutResponse)
    } else {
        None
    }
}

async fn player_one(service: Option<GattDeviceService>) -> Result<()> {
    let chars = service
        .ok_or("服务不可用")?
        .GetCharacteristicsForUuidWithCacheModeAsync(COMMAND, BluetoothCacheMode::Uncached)?
        .await?;
    if chars.Status()? != GattCommunicationStatus::Success || chars.Characteristics()?.Size()? != 1
    {
        return Err("玩家灯特征不可用".into());
    }
    let c = chars.Characteristics()?.GetAt(0)?;
    let mode = write_mode(c.CharacteristicProperties()?).ok_or("玩家灯不可写")?;
    let writer = windows::Storage::Streams::DataWriter::new()?;
    writer.WriteBytes(&PLAYER_ONE)?;
    let status = c
        .WriteValueWithOptionAsync(&writer.DetachBuffer()?, mode)?
        .await?;
    if status != GattCommunicationStatus::Success {
        return Err("玩家灯写入失败".into());
    }
    Ok(())
}

/// Every attempt owns its callbacks and channels, including partial setup.
pub struct Connection {
    device: BluetoothLEDevice,
    service: Option<GattDeviceService>,
    notify: Option<(GattCharacteristic, i64)>,
    status: Option<i64>,
    preference: Option<BluetoothLEPreferredConnectionParametersRequest>,
    pub stream: Stream,
    pub lost: watch::Receiver<bool>,
    pub origin: Instant,
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some((c, t)) = self.notify.take() {
            let _ = c.RemoveValueChanged(t);
        }
        if let Some(t) = self.status.take() {
            let _ = self.device.RemoveConnectionStatusChanged(t);
        }
        if let Some(r) = self.preference.take() {
            let _ = r.Close();
        }
        if let Some(s) = self.service.take() {
            let _ = s.Close();
        }
        let _ = self.device.Close();
    }
}

impl Connection {
    pub(crate) fn player_light(&self) -> impl Future<Output = Result<()>> + use<> {
        player_one(self.service.clone())
    }
    pub async fn open(target: Candidate, fast: bool) -> Result<Self> {
        let device = BluetoothLEDevice::FromBluetoothAddressWithBluetoothAddressTypeAsync(
            target.addr,
            target.kind,
        )?
        .await?;
        let (pipe, stream) = channel();
        let (signal, lost) = watch::channel(false);
        let mut conn = Self {
            device,
            service: None,
            notify: None,
            status: None,
            preference: None,
            stream,
            lost,
            origin: Instant::now(),
        };
        let services = conn
            .device
            .GetGattServicesForUuidWithCacheModeAsync(SERVICE, BluetoothCacheMode::Uncached)?
            .await?;
        if services.Status()? != GattCommunicationStatus::Success
            || services.Services()?.Size()? == 0
        {
            return Err(format!("无法发现手柄服务，GATT {:?}", services.Status()?).into());
        }
        let service = services.Services()?.GetAt(0)?;
        conn.service = Some(service.clone());
        conn.status =
            Some(conn.device.ConnectionStatusChanged(&TypedEventHandler::<
                BluetoothLEDevice,
                windows::core::IInspectable,
            >::new(move |device, _| {
                if device.ok()?.ConnectionStatus()? == BluetoothConnectionStatus::Disconnected {
                    let _ = signal.send(true);
                }
                Ok(())
            }))?);
        let chars = service
            .GetCharacteristicsForUuidWithCacheModeAsync(INPUT, BluetoothCacheMode::Uncached)?
            .await?;
        if chars.Status()? != GattCommunicationStatus::Success
            || chars.Characteristics()?.Size()? == 0
        {
            return Err(format!("找不到 Pro 输入特征，GATT {:?}", chars.Status()?).into());
        }
        let c = chars.Characteristics()?.GetAt(0)?;
        if fast {
            conn.set_fast(true);
            eprintln!("{}", conn.preference_status(true));
        }
        let origin = Instant::now();
        conn.origin = origin;
        let token = c.ValueChanged(&TypedEventHandler::<
            GattCharacteristic,
            GattValueChangedEventArgs,
        >::new(move |_, args| {
            let mut f = Frame::new(origin.elapsed());
            f.len = read(args.ok()?.CharacteristicValue()?, &mut f.bytes)?;
            f.redact();
            pipe.send(f);
            Ok(())
        }))?;
        conn.notify = Some((c.clone(), token));
        let status = c
            .WriteClientCharacteristicConfigurationDescriptorAsync(
                GattClientCharacteristicConfigurationDescriptorValue::Notify,
            )?
            .await?;
        if status != GattCommunicationStatus::Success {
            return Err(format!("订阅通知失败 {status:?}").into());
        }
        if conn.device.ConnectionStatus()? != BluetoothConnectionStatus::Connected {
            return Err("订阅时连接已断开".into());
        }
        Ok(conn)
    }
    pub(crate) fn set_fast(&mut self, fast: bool) {
        if !fast {
            if let Some(req) = self.preference.take() {
                let _ = req.Close();
            }
        } else if self.preference.is_none() {
            self.preference = BluetoothLEPreferredConnectionParameters::ThroughputOptimized()
                .and_then(|pref| self.device.RequestPreferredConnectionParameters(&pref))
                .ok();
        }
    }
    pub(crate) fn preference_status(&self, fast: bool) -> &'static str {
        use BluetoothLEPreferredConnectionParametersRequestStatus as Status;
        if !fast {
            return "系统默认";
        }
        match self.preference.as_ref().and_then(|r| r.Status().ok()) {
            Some(Status::Success) => "高吞吐请求成功",
            Some(Status::AccessDenied) => "高吞吐权限不足",
            Some(Status::DeviceNotAvailable) => "高吞吐不可用",
            Some(_) => "高吞吐状态未知",
            None => "高吞吐请求失败",
        }
    }
    pub fn parameters(&self) -> windows::core::Result<(u16, u16, u16)> {
        let p = self.device.GetConnectionParameters()?;
        Ok((
            p.ConnectionInterval()?,
            p.ConnectionLatency()?,
            p.LinkTimeout()?,
        ))
    }
}

#[test]
fn pro_rumble_encodes_two_sequenced_motor_blocks_and_stop() {
    let p = rumble_packet(17, [[255, 0], [0, 0]]);
    assert_eq!(p.len(), 33);
    assert_eq!((p[0], p[1], p[17]), (0, 0x51, 0x51));
    assert_eq!(&p[2..7], &p[7..12]);
    assert_eq!(&p[2..7], &p[12..17]);
    let stop = rumble_packet(0, [[0; 2]; 2]);
    assert_ne!(&p[2..17], &stop[2..17]);
    assert_eq!(&p[18..], &stop[18..]);
    assert_eq!(&stop[2..7], &[0xe1, 0, 0x10, 0x1e, 0]);
    assert_ne!(&rumble_packet(0, [[0, 0], [0, 255]])[18..], &stop[18..]);
}

// Pro Controller 2 GATT output report 0x02. Each actuator receives three
// identical 40-bit frames. Frequencies are encoded, not values in Hz.
fn rumble_packet(seq: u8, levels: Vibration) -> [u8; 33] {
    let mut report = [0; 33];
    for (i, block) in report[1..].as_chunks_mut::<16>().0.iter_mut().enumerate() {
        block[0] = 0x50 | (seq & 15);
        let amplitude = |value: u8| u64::from(value) * 360 / 255;
        let [low, high] = levels[i].map(amplitude);

        let frame = (0xe1u64 | (low << 10) | (0x1e1 << 20) | (high << 30)).to_le_bytes();
        for sample in block[1..].as_chunks_mut::<5>().0 {
            sample.copy_from_slice(&frame[..5]);
        }
    }
    report
}

impl Connection {
    pub(crate) fn drive_rumble<'a>(
        &self,
        levels: impl Fn() -> Vibration + 'a,
        status: &'a std::cell::Cell<&'static str>,
    ) -> impl Future<Output = ()> + 'a {
        let service = self.service.clone();
        async move {
            if rumble_loop(service, levels, status).await.is_err() {
                status.set("震动通道不可用，请重新连接");
            }
        }
    }
}

async fn rumble_loop(
    service: Option<GattDeviceService>,
    levels: impl Fn() -> Vibration,
    status: &std::cell::Cell<&'static str>,
) -> Result<()> {
    use tokio::time::{MissedTickBehavior, interval, timeout};
    const MOTOR: GUID = GUID::from_u128(0xcc483f51_9258_427d_a939_630c31f72b05);
    let chars = timeout(Duration::from_secs(2), async {
        service
            .ok_or(windows::core::Error::empty())?
            .GetCharacteristicsForUuidWithCacheModeAsync(MOTOR, BluetoothCacheMode::Uncached)?
            .await
    })
    .await??;
    if chars.Status()? != GattCommunicationStatus::Success || chars.Characteristics()?.Size()? != 1
    {
        return Err("缺少震动特征".into());
    }
    let motor = chars.Characteristics()?.GetAt(0)?;
    if !motor
        .CharacteristicProperties()?
        .contains(GattCharacteristicProperties::WriteWithoutResponse)
    {
        return Err("震动通道不可写".into());
    }
    let mut ticks = interval(Duration::from_millis(20));
    ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut active = false;
    let mut seq = 0u8;
    status.set("震动通道就绪");
    loop {
        ticks.tick().await;
        let values = levels();
        if !active && values == [[0; 2]; 2] {
            continue;
        }
        let writer = windows::Storage::Streams::DataWriter::new()?;
        writer.WriteBytes(&rumble_packet(seq, values))?;
        let op = motor.WriteValueWithOptionAsync(
            &writer.DetachBuffer()?,
            GattWriteOption::WriteWithoutResponse,
        )?;
        if timeout(Duration::from_millis(500), async { op.await }).await??
            != GattCommunicationStatus::Success
        {
            return Err("震动写入失败".into());
        }
        active = values != [[0; 2]; 2];
        seq = seq.wrapping_add(1);
        status.set(if active {
            "震动发送中"
        } else {
            "震动已停止"
        });
    }
}
