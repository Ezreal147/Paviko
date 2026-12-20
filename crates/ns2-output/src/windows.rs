//! Dedicated VIIPER instance. Authentication keys and imported USB devices
//! belong to one generation only. Never attach to an already running service.
use super::*;
use std::{
    net::{Ipv4Addr, SocketAddrV4},
    os::windows::{
        fs::MetadataExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
};
use tokio::{
    io::AsyncReadExt,
    process::{Child, Command},
    time::sleep,
};
use viiper_client::{
    AsyncDeviceStream, AsyncViiperClient, DeviceCreateRequest, devices::xbox360::Xbox360Input,
};
use windows_sys::Win32::{
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
    },
    Networking::WinSock::AF_INET,
    System::{JobObjects::*, Threading::CREATE_NO_WINDOW},
    UI::Input::XboxController::{XINPUT_STATE, XInputGetState},
};

const SERVER: &str = r"C:\Program Files\VIIPER\viiper.exe";
const USBIP: &str = r"C:\Program Files\USBip\usbip.exe";
const USB_URL: &str = "usbip://127.0.0.1:3241/";
const API_ADDR: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 3242);
const POLL: Duration = Duration::from_millis(100);

fn input(pad: Xbox) -> Xbox360Input {
    let [lx, ly, rx, ry] = pad.sticks;
    let [lt, rt] = pad.triggers;
    Xbox360Input {
        buttons: pad.buttons.into(),
        lt,
        rt,
        lx,
        ly,
        rx,
        ry,
        reserved: [0; 6],
    }
}

fn command(exe: &'static str) -> Result<Command, Fault> {
    // Both installation directories and helper DLLs must be admin-managed.
    let file = Path::new(exe);
    for path in file.ancestors() {
        let meta = path.symlink_metadata().map_err(|_| Fault::Missing)?;
        if meta.file_attributes() & 0x400 != 0 || (path == file && !meta.is_file()) {
            return Err(Fault::Missing);
        }
    }
    let mut cmd = Command::new(file);
    cmd.kill_on_drop(true)
        .creation_flags(CREATE_NO_WINDOW)
        .env_clear()
        .env("SystemRoot", r"C:\Windows")
        .env("PATH", r"C:\Windows\System32")
        .current_dir(file.parent().unwrap())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(cmd)
}

async fn usbip(args: &[&str]) -> Result<String, Fault> {
    let mut cmd = command(USBIP)?;
    let result = timeout(
        Duration::from_secs(2),
        cmd.args(args).stdout(Stdio::piped()).output(),
    )
    .await
    .map_err(|_| Fault::Mount)?
    .map_err(|_| Fault::Missing)?;
    if !result.status.success() {
        return Err(Fault::Mount);
    }
    Ok(String::from_utf8_lossy(&result.stdout).into_owned())
}

// Killing this job drops the USB/IP connection even when the UI crashes.
fn supervise(child: &Child) -> Result<OwnedHandle, Fault> {
    let process = child.raw_handle().ok_or(Fault::Start)?;
    // SAFETY: child is borrowed for the duration of assignment. The anonymous
    // job handle is owned here and the kernel copies the entire limit struct.
    unsafe {
        let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if handle.is_null() {
            return Err(Fault::Start);
        }
        let job = OwnedHandle::from_raw_handle(handle);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of_val(&limits) as u32,
        ) == 0
            || AssignProcessToJobObject(job.as_raw_handle(), process) == 0
        {
            return Err(Fault::Start);
        }
        Ok(job)
    }
}

fn owns_listeners(pid: u32) -> bool {
    // MIB_TCPTABLE_OWNER_PID consists of a DWORD count and DWORD-aligned rows.
    let mut buf = vec![0u32; 16384];
    let mut size = (buf.len() * size_of::<u32>()) as u32;
    // SAFETY: buf is DWORD aligned, size describes its writable region.
    let res = unsafe {
        GetExtendedTcpTable(
            buf.as_mut_ptr().cast(),
            &mut size,
            0,
            AF_INET.into(),
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        )
    };
    let count = buf[0] as usize;
    if res != 0 || count > (buf.len() - 1) * 4 / size_of::<MIB_TCPROW_OWNER_PID>() {
        return false;
    }
    // SAFETY: count is bounded above and the API returned valid IPv4 rows.
    let rows = unsafe {
        std::slice::from_raw_parts(buf[1..].as_ptr().cast::<MIB_TCPROW_OWNER_PID>(), count)
    };
    [3241, 3242].into_iter().all(|port| {
        let mut listeners = rows
            .iter()
            .filter(|r| u16::from_be(r.dwLocalPort as u16) == port);
        listeners.next().is_some_and(|r| {
            r.dwOwningPid == pid
                && Ipv4Addr::from(r.dwLocalAddr.to_ne_bytes()) == Ipv4Addr::LOCALHOST
        }) && listeners.next().is_none()
    })
}

fn connected(slot: u32) -> bool {
    // SAFETY: slot is 0..4, XInput receives a writable state buffer.
    unsafe { XInputGetState(slot, &mut XINPUT_STATE::default()) == 0 }
}
fn slots() -> u8 {
    (0..4)
        .filter(|&slot| connected(slot))
        .fold(0, |bits, slot| bits | (1 << slot))
}
fn new_slot(before: u8, after: u8) -> Option<u32> {
    let added = after & !before;
    (before & after == before && added.count_ones() == 1).then(|| added.trailing_zeros())
}
fn unique_import(listing: &str, port: u8, bus: &str) -> bool {
    listing.matches(USB_URL).count() == 1 && imported(listing, port, bus)
}
fn imported(listing: &str, port: u8, bus: &str) -> bool {
    let url = format!("-> {USB_URL}{bus}");
    let mut current = None;
    for line in listing.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("Port ") {
            current = rest
                .split_once(':')
                .and_then(|(number, _)| number.parse::<u8>().ok());
        } else if current == Some(port) && line == url {
            return true;
        }
    }
    false
}

#[derive(Default)]
pub(super) struct Viiper {
    disconnected: Arc<AtomicBool>,
    child: Option<Child>,
    job: Option<OwnedHandle>,
    config: Option<tempfile::TempDir>,
    stream: Option<AsyncDeviceStream>,
    import_bus: Option<String>,
    slot: Option<u32>,
    last_check: Option<Instant>,
}

impl Viiper {
    async fn launch(&mut self) -> Result<AsyncViiperClient, Fault> {
        let mut server = command(SERVER)?;
        if usbip(&["--version"])
            .await
            .map_err(|_| Fault::Missing)?
            .trim()
            != "0.9.8.1"
        {
            return Err(Fault::Missing);
        }
        // Querying imported devices requires an active usbip-win2 controller.
        let listing = usbip(&["port"]).await.map_err(|_| Fault::Missing)?;
        if listing.contains(USB_URL) {
            return Err(Fault::Cleanup);
        }
        // Private app data prevents reuse of an existing user's key or server
        // configuration. The server generates a new key on its first launch.
        let config = tempfile::tempdir().map_err(|_| Fault::Start)?;
        let key = config.path().join(r"VIIPER\viiper.key.txt");
        let child = server
            .env("APPDATA", config.path())
            .env("TEMP", config.path())
            .env("TMP", config.path())
            .args([
                // VIIPER 0.10.1 defaults to the TUI if a flag precedes the subcommand.
                "server",
                "--update-notify=none",
                "--no-tray",
                "--api.auto-attach-local-client=false",
                "--api.require-localhost-auth=true",
                "--usb.addr=127.0.0.1:3241",
                "--api.addr=127.0.0.1:3242",
                "--usb.report-buffer=16",
            ])
            .spawn()
            .map_err(|_| Fault::Start)?;
        self.job = Some(supervise(&child)?);
        self.config = Some(config);
        self.child = Some(child);
        let child = self.child.as_mut().unwrap();
        loop {
            if child.try_wait().map_err(|_| Fault::Start)?.is_some() {
                return Err(Fault::Start);
            }
            if owns_listeners(child.id().ok_or(Fault::Start)?) {
                break;
            }
            sleep(POLL).await;
        }
        let password = tokio::fs::read_to_string(&key)
            .await
            .map_err(|_| Fault::Start)?;
        if password.trim().is_empty() {
            return Err(Fault::Start);
        }
        let api = AsyncViiperClient::new_with_password(API_ADDR.into(), password.trim().to_owned());
        let identity = api.ping().await.map_err(|_| Fault::Start)?;
        if identity.server != "VIIPER" || !matches!(identity.version.as_str(), "v0.10.1" | "0.10.1")
        {
            return Err(Fault::Start);
        }
        tokio::fs::remove_file(key)
            .await
            .map_err(|_| Fault::Start)?;
        Ok(api)
    }

    // --once only governs the initial attempt. A later transport loss queues
    // a new request in usbip-win2 even after the port disappears.
    async fn stop_reconnect(bus: &str) -> Result<(), Fault> {
        usbip(&[
            "--tcp-port",
            "3241",
            "attach",
            "-r",
            "127.0.0.1",
            "-b",
            bus,
            "--stop",
        ])
        .await
        .map(|_| ())
        .map_err(|_| Fault::Cleanup)
    }

    async fn attach(&mut self, bus: &str) -> Result<(), Fault> {
        self.import_bus = Some(bus.to_owned());
        Self::stop_reconnect(bus).await?;
        if usbip(&["port"]).await?.contains(USB_URL) {
            return Err(Fault::Cleanup);
        }
        let before = slots();
        if before == 15 {
            return Err(Fault::Mount);
        }
        let result = usbip(&[
            "--tcp-port",
            "3241",
            "attach",
            "-r",
            "127.0.0.1",
            "-b",
            bus,
            "--terse",
            "--once",
        ])
        .await?;
        let port = result
            .trim()
            .parse::<u8>()
            .ok()
            .filter(|&p| p > 0)
            .ok_or(Fault::Mount)?;
        for _ in 0..40 {
            if let Some(slot) = new_slot(before, slots()) {
                let listing = usbip(&["port"]).await?;
                if !unique_import(&listing, port, bus) {
                    return Err(Fault::Mount);
                }
                self.slot = Some(slot);
                return Ok(());
            }
            sleep(POLL).await;
        }
        Err(Fault::Mount)
    }

    async fn wait_unmounted(&self) -> Result<(), Fault> {
        loop {
            let listing = usbip(&["port"]).await?;
            if !listing.contains(USB_URL) && !self.slot.is_some_and(connected) {
                return Ok(());
            }
            sleep(Duration::from_millis(200)).await;
        }
    }
}

impl GamepadOutput for Viiper {
    async fn start(&mut self, feedback: Feedback) -> Result<(), Fault> {
        let api = self.launch().await?;
        let id = api.bus_create(None).await.map_err(|_| Fault::Start)?.bus_id;
        let device = api
            .bus_device_add(
                id,
                &DeviceCreateRequest {
                    r#type: Some("xbox360".into()),
                    id_vendor: None,
                    id_product: None,
                    device_specific: None,
                },
            )
            .await
            .map_err(|_| Fault::Start)?;
        let dev = device.dev_id.parse::<u32>().map_err(|_| Fault::Start)?;
        if device.bus_id != id || device.r#type != "xbox360" {
            return Err(Fault::Start);
        }
        let mut stream = api
            .connect_device(id, &device.dev_id)
            .await
            .map_err(|_| Fault::Start)?;
        // VIIPER Xbox360Output is two bytes, left then right.
        self.disconnected = Arc::new(AtomicBool::new(false));
        let flag = self.disconnected.clone();
        stream
            .on_disconnect(move || flag.store(true, Ordering::Release))
            .map_err(|_| Fault::Start)?;
        stream
            .on_output(move |reader| {
                let feedback = feedback.clone();
                async move {
                    let mut levels = [0; 2];
                    reader.lock().await.read_exact(&mut levels).await?;
                    feedback.set(levels);
                    Ok(())
                }
            })
            .map_err(|_| Fault::Start)?;
        self.stream = Some(stream);
        if !owns_listeners(
            self.child
                .as_ref()
                .and_then(Child::id)
                .ok_or(Fault::Start)?,
        ) {
            return Err(Fault::Start);
        }
        self.attach(&format!("{id}-{dev}")).await
    }

    fn health(&mut self) -> Result<(), Fault> {
        if self.disconnected.load(Ordering::Acquire) {
            return Err(Fault::Send);
        }
        if self
            .last_check
            .is_none_or(|last| last.elapsed() >= Duration::from_millis(250))
        {
            let child = self.child.as_mut().ok_or(Fault::Send)?;
            if child.try_wait().map_err(|_| Fault::Send)?.is_some()
                || !self.slot.is_some_and(connected)
            {
                return Err(Fault::Send);
            }
            self.last_check = Some(Instant::now());
        }
        Ok(())
    }
    async fn send(&mut self, pad: Xbox) -> Result<(), Fault> {
        self.health()?;
        self.stream
            .as_ref()
            .ok_or(Fault::Send)?
            .send(&input(pad))
            .await
            .map_err(|_| Fault::Send)
    }

    async fn release(&mut self) -> Result<(), Fault> {
        self.stream.take();
        self.last_check = None;
        // Close only our own job. USB/IP disconnect tears down its transient
        // import without risking detach of an unrelated device on a reused port.
        self.job.take();
        if let Some(child) = self.child.as_mut() {
            timeout(Duration::from_secs(1), child.wait())
                .await
                .map_err(|_| Fault::Cleanup)?
                .map_err(|_| Fault::Cleanup)?;
        }
        self.child.take();
        self.config.take();
        if let Some(bus) = self.import_bus.as_deref() {
            let removed = timeout(Duration::from_secs(3), self.wait_unmounted())
                .await
                .map_err(|_| Fault::Cleanup);
            Self::stop_reconnect(bus).await?;
            removed??;
        }
        self.import_bus = None;
        self.slot = None;
        Ok(())
    }
}

#[test]
fn rejects_duplicate_import_even_before_second_xinput_slot_appears() {
    let first = "Port 01: device in use\n -> usbip://127.0.0.1:3241/1-1\n";
    let second = first.replace("Port 01", "Port 02");
    assert!(unique_import(first, 1, "1-1"));
    assert!(!unique_import(&format!("{first}{second}"), 1, "1-1"));
    assert!(unique_import(
        &format!("{first}{}", second.replace("3241", "3240")),
        1,
        "1-1"
    ));
}
#[test]
fn match_only_our_import() {
    let listing = "Port 03: device in use at High Speed\n -> usbip://127.0.0.1:3241/1-2\nPort 04: device in use at Low Speed\n -> usbip://127.0.0.1:3241/1-20\n";
    assert!(imported(listing, 3, "1-2"));
    assert!(!imported(listing, 4, "1-2"));
    assert!(!imported(listing, 3, "1-20"));
}
#[test]
fn gamepad_wire_preserves_full_state() {
    use viiper_client::DeviceInput;
    let report = input(Xbox {
        buttons: 0x9081,
        triggers: [255, 42],
        sticks: [32767, -32768, 1, -2],
    });
    assert_eq!(
        report.to_bytes(),
        [
            0x81, 0x90, 0, 0, 255, 42, 255, 127, 0, 128, 1, 0, 254, 255, 0, 0, 0, 0, 0, 0
        ]
    );
}
#[test]
fn only_one_new_slot_without_displacing_existing_controllers() {
    assert_eq!(new_slot(0b0101, 0b1101), Some(3));
    assert_eq!(new_slot(0b0101, 0b0101), None);
    assert_eq!(new_slot(0b0101, 0b1001), None);
    assert_eq!(new_slot(0b0101, 0b1111), None);
}
