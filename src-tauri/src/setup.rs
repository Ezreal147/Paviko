//! Installation is opt-in. No URLs, paths, scripts or flags cross IPC.
use serde::{Deserialize, Serialize};
use std::{
    os::windows::process::CommandExt,
    process::{Command, Output},
    sync::Mutex,
};

const VERIFY: &str = include_str!("verify.ps1");
const INSTALL: &str = include_str!("install.ps1");
const CHECK: &str = include_str!("check.ps1");
pub(crate) static INSTALL_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Component {
    Viiper,
    Usbip,
}

#[derive(Serialize)]
pub struct Components {
    viiper: bool,
    usbip: bool,
}

fn powershell(script: &str) -> Result<Output, &'static str> {
    Command::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
        .current_dir(r"C:\Windows\System32")
        .env(
            "PSModulePath",
            r"C:\Windows\System32\WindowsPowerShell\v1.0\Modules",
        )
        .env("PATH", r"C:\Windows\System32;C:\Windows")
        .creation_flags(0x08000000)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .output()
        .map_err(|_| "无法启动 Windows PowerShell，请检查系统权限。")
}

fn inspect() -> Result<Components, &'static str> {
    let out = powershell(CHECK)?;
    let mask = match (out.status.success(), out.stdout.trim_ascii()) {
        (true, [n @ b'0'..=b'3']) => n - b'0',
        _ => return Err("未能检测组件，请重新检查。"),
    };
    Ok(Components {
        viiper: mask & 1 != 0,
        usbip: mask & 2 != 0,
    })
}

#[tauri::command]
pub async fn components() -> Result<Components, &'static str> {
    tauri::async_runtime::spawn_blocking(inspect)
        .await
        .map_err(|_| "检测中断")?
}

fn result(code: i32, component: Component) -> Result<&'static str, &'static str> {
    match code {
        0 => Ok(match component {
            Component::Viiper => "VIIPER 已安装。两个组件都安装后，可重试 Xbox 输出。",
            Component::Usbip => "usbip-win2 安装向导已完成。请重启 Windows 后再使用游戏输出。",
        }),
        20 => Err("已取消安装。"),
        21 => Err("下载失败，请检查到 GitHub 的网络连接后重试。"),
        22 => Err("文件哈希或发布者签名校验失败，已停止安装。"),
        23 => Err("无法写入安装目录，请检查权限或移除冲突版本。"),
        24 => Err("驱动安装向导异常结束，请检查系统中的 USBip 安装状态。"),
        _ => Err("安装未完成，请检查管理员授权及系统策略。"),
    }
}

fn launcher(component: Component) -> String {
    let name = match component {
        Component::Viiper => "viiper",
        Component::Usbip => "usbip",
    };
    format!(
        r#"
$ErrorActionPreference = 'Stop'
$body = {{
    $component = '{name}'
    {VERIFY}
    {INSTALL}
}}
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($body.ToString()))
try {{
    $proc = Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -Verb RunAs -WindowStyle Hidden -WorkingDirectory 'C:\Windows\System32' -ArgumentList '-NoProfile','-NonInteractive','-EncodedCommand',$encoded -Wait -PassThru
    exit $proc.ExitCode
}} catch {{
    if ($_.Exception.GetBaseException().NativeErrorCode -eq 1223) {{ exit 20 }}
    exit 25
}}
"#
    )
}

#[tauri::command]
pub async fn install_component(
    state: tauri::State<'_, crate::Shared>,
    component: Component,
) -> Result<&'static str, &'static str> {
    let backend = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = INSTALL_LOCK
            .try_lock()
            .map_err(|_| "另一个组件正在安装。")?;
        if matches!(backend.output.status().state.as_str(), "starting" | "ready") {
            return Err("请先关闭游戏输出再安装组件。");
        }
        let out = powershell(&launcher(component))?;
        let message = result(out.status.code().unwrap_or(-1), component)?;
        let current = inspect()?;
        if !match component {
            Component::Viiper => current.viiper,
            Component::Usbip => current.usbip,
        } {
            return Err("未检测到指定版本，请检查安装目录。");
        }
        Ok(message)
    })
    .await
    .map_err(|_| "安装中断")?
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_arbitrary_targets_and_reports_installer_failures() {
        assert!(serde_json::from_str::<Component>("\"other\"").is_err());
        assert!(result(20, Component::Viiper).unwrap_err().contains("取消"));
        assert!(result(22, Component::Usbip).unwrap_err().contains("校验"));
        assert!(result(0, Component::Usbip).unwrap().contains("重启"));
        assert!(result(37, Component::Viiper).is_err());
    }

    #[test]
    fn launcher_encodes_only_the_selected_package_without_running_it() {
        for (component, name) in [(Component::Viiper, "viiper"), (Component::Usbip, "usbip")] {
            let script = launcher(component);
            let (payload, _) = script
                .split_once("try {\n    $proc = Start-Process")
                .unwrap();
            let dry_run = format!(
                "{payload}\n[Console]::Write([Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($encoded)))"
            );
            let out = powershell(&dry_run).unwrap();
            assert!(out.status.success());
            let body = String::from_utf8(out.stdout).unwrap();
            assert!(body.contains(&format!("$component = '{name}'")));
            assert!(body.contains("Test-Package $file $hash $publisher"));
            assert!(body.trim_end().ends_with("exit 0"));
        }
    }

    #[test]
    fn embedded_scripts_parse_and_invalid_download_never_passes_verification() {
        let script = format!(
            "{}\nfunction CheckSyntax {{\n{}\n{}\n}}\nif (Test-Package 'C:\\Windows\\System32\\cmd.exe' 'bad' 'bad') {{ exit 1 }}\nexit 0",
            VERIFY, INSTALL, CHECK
        );
        assert!(powershell(&script).unwrap().status.success());
    }
}
