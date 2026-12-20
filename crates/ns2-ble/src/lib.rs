//! Windows BLE discovery, input notifications and desktop player light.
use ns2_core::is_pro;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};
use windows::{
    Devices::{
        Bluetooth::{Advertisement::*, GenericAttributeProfile::*, *},
        Radios::RadioState,
    },
    Foundation::TypedEventHandler,
    Storage::Streams::{DataReader, IBuffer},
    core::GUID,
};

mod connection;
pub mod desktop;
#[cfg(test)]
mod tests;
pub use connection::Connection;
/// Left and right actuators, each with low and high frequency amplitudes.
pub type Vibration = [[u8; 2]; 2];
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Keep the WinRT apartment alive on the thread driving BLE futures.
pub struct Apartment(std::marker::PhantomData<std::rc::Rc<()>>);
impl Apartment {
    pub fn enter() -> windows::core::Result<Self> {
        use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
        // SAFETY: the !Send guard balances this call on the same thread.
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        Ok(Self(std::marker::PhantomData))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: only created after successful RoInitialize.
        unsafe { windows::Win32::System::WinRT::RoUninitialize() }
    }
}

pub async fn check() -> Result<()> {
    let adapter = BluetoothAdapter::GetDefaultAsync()?
        .await
        .map_err(|_| "找不到默认蓝牙适配器，检查设备及蓝牙权限")?;
    if !adapter.IsCentralRoleSupported()? {
        return Err("适配器不支持 BLE Central".into());
    }
    let radio = adapter.GetRadioAsync()?.await?;
    if radio.State()? != RadioState::On {
        return Err("蓝牙未开启，请检查 Windows 蓝牙设置".into());
    }
    Ok(())
}
#[derive(Clone, Copy)]
pub struct Candidate {
    addr: u64,
    kind: BluetoothAddressType,
    pub rssi: i16,
}
impl Candidate {
    pub fn suffix(self) -> u16 {
        self.addr as u16
    }
    pub fn same(self, other: Self) -> bool {
        self.addr == other.addr && self.kind == other.kind
    }
}
fn remember(list: &mut Vec<Candidate>, next: Candidate) {
    if let Some(old) = list.iter_mut().find(|a| a.same(next)) {
        *old = next
    } else {
        list.push(next)
    }
}
pub fn choose(list: &[Candidate], index: Option<usize>) -> Result<Candidate> {
    match (list, index) {
        ([], _) => Err("未发现手柄，请拔掉 USB，长按 SYNC 并检查是否被占用".into()),
        ([one], None) => Ok(*one),
        (_, Some(i)) if i > 0 && i <= list.len() => Ok(list[i - 1]),
        _ => Err("请从本次扫描结果中选择一个手柄".into()),
    }
}
struct Scan(BluetoothLEAdvertisementWatcher, i64);
impl Drop for Scan {
    fn drop(&mut self) {
        let _ = self.0.Stop();
        let _ = self.0.RemoveReceived(self.1);
    }
}
fn read(buf: IBuffer, bytes: &mut [u8]) -> windows::core::Result<usize> {
    let n = buf.Length()? as usize;
    if n <= bytes.len() {
        DataReader::FromBuffer(&buf)?.ReadBytes(&mut bytes[..n])?;
    }
    Ok(n)
}

pub async fn scan(only: Option<Candidate>) -> Result<Vec<Candidate>> {
    scan_with_stats(only, &mut ScanStats::default()).await
}
#[derive(Default, Debug)]
pub struct ScanStats {
    pub advertisements: usize,
    pub nintendo: usize,
    pub pro: usize,
    pub connectable_pro: usize,
    pub discovery: usize,
}

pub async fn scan_with_stats(
    only: Option<Candidate>,
    stats: &mut ScanStats,
) -> Result<Vec<Candidate>> {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    };
    let counters = Arc::new([const { AtomicUsize::new(0) }; 5]);
    let counts = counters.clone();
    check().await?;
    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    watcher.SetScanningMode(BluetoothLEScanningMode::Active)?;
    let (tx, mut rx) = mpsc::channel(32);
    let token = watcher.Received(&TypedEventHandler::<
        BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementReceivedEventArgs,
    >::new(move |_, args| {
        let ad = args.ok()?;
        counts[0].fetch_add(1, Relaxed);
        for part in ad.Advertisement()?.ManufacturerData()? {
            let company = part.CompanyId()?;
            if company != 0x553 {
                continue;
            }
            counts[1].fetch_add(1, Relaxed);
            let mut buf = [0; 64];
            let n = read(part.Data()?, &mut buf)?;
            if n >= 7 && buf[3..7] == [0x7e, 5, 0x69, 0x20] {
                counts[2].fetch_add(1, Relaxed);
                if ad.IsConnectable()? {
                    counts[3].fetch_add(1, Relaxed);
                }
            }
            if !ad.IsConnectable()? {
                continue;
            }
            if n <= buf.len() && is_pro(company, &buf[..n]) {
                counts[4].fetch_add(1, Relaxed);
                let next = Candidate {
                    addr: ad.BluetoothAddress()?,
                    kind: ad.BluetoothAddressType()?,
                    rssi: ad.RawSignalStrengthInDBm()?,
                };
                if only.is_none_or(|target| target.same(next)) {
                    let _ = tx.try_send(next);
                }
            }
        }
        Ok(())
    }))?;
    let guard = Scan(watcher, token);
    guard.0.Start()?;
    let mut found = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let mut until = deadline;
    loop {
        if guard.0.Status()? == BluetoothLEAdvertisementWatcherStatus::Aborted {
            return Err("Windows 已中止蓝牙扫描".into());
        }
        if tokio::time::Instant::now() >= until {
            break;
        }
        if let Ok(Some(next)) = tokio::time::timeout(Duration::from_millis(100), rx.recv()).await {
            if found.is_empty() {
                until = deadline.min(tokio::time::Instant::now() + Duration::from_millis(700));
            }
            remember(&mut found, next);
        }
    }
    *stats = ScanStats {
        advertisements: counters[0].load(Relaxed),
        nintendo: counters[1].load(Relaxed),
        pro: counters[2].load(Relaxed),
        connectable_pro: counters[3].load(Relaxed),
        discovery: counters[4].load(Relaxed),
    };
    Ok(found)
}

pub struct Frame {
    pub at: Duration,
    pub epoch: u64,
    bytes: [u8; 63],
    pub len: usize,
}
impl Frame {
    fn new(at: Duration) -> Self {
        Self {
            at,
            epoch: 0,
            bytes: [0; 63],
            len: 0,
        }
    }
    pub fn payload(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or_default()
    }
    pub fn redact(&mut self) {
        self.bytes[15..].fill(0)
    }
}
struct Pipe {
    tx: mpsc::Sender<Frame>,
    reset: watch::Sender<u64>,
}
pub struct Stream {
    pub frames: mpsc::Receiver<Frame>,
    pub reset: watch::Receiver<u64>,
}
fn channel() -> (Pipe, Stream) {
    let (tx, frames) = mpsc::channel(32);
    let (reset, rx) = watch::channel(0);
    (Pipe { tx, reset }, Stream { frames, reset: rx })
}
impl Pipe {
    fn send(&self, mut f: Frame) {
        f.epoch = *self.reset.borrow();
        if let Err(mpsc::error::TrySendError::Full(_)) = self.tx.try_send(f) {
            self.reset.send_modify(|e| *e += 1);
        }
    }
}
