use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use super::autostart::clean_executable_path;

pub(crate) const AUTOSTART_TASK_NAME: &str = "LimzShellAutoStart";
const AUTOSTART_ARG: &str = "--autostart";

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn unescape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find('&') {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 1..];
        if let Some(semi) = after.find(';').filter(|&p| p <= 10) {
            let decoded = match &after[..semi] {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

pub(crate) fn encode_utf16_le_bom(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(2 + text.len() * 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

fn decode_schtasks_output(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let (chunks, _) = rest.as_chunks::<2>();
        let units: Vec<u16> = chunks
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

pub(crate) fn resolve_current_user_id() -> Option<String> {
    let username = env::var("USERNAME").ok().map(|s| s.trim().to_string())?;
    if username.is_empty() {
        return None;
    }
    match env::var("USERDOMAIN").ok().map(|s| s.trim().to_string()) {
        Some(domain) if !domain.is_empty() => Some(format!("{domain}\\{username}")),
        _ => Some(username),
    }
}

/// Builds a per-user `LeastPrivilege` Task Scheduler XML with `PT0S` logon delay (never Admin).
pub(crate) fn build_autostart_task_xml(exe_path: &Path, user_id: &str) -> String {
    let clean_exe = clean_executable_path(exe_path);
    let exe_str = clean_exe.to_string_lossy();
    let working_dir = clean_exe
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();

    let esc_user = escape_xml(user_id.trim());
    let esc_exe = escape_xml(&exe_str);
    let esc_dir = escape_xml(&working_dir);

    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>LimzShell instant startup launcher</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{esc_user}</UserId>
      <Delay>PT0S</Delay>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{esc_user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{esc_exe}</Command>
      <Arguments>{AUTOSTART_ARG}</Arguments>
      <WorkingDirectory>{esc_dir}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#
    )
}

fn extract_tag_value<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim())
}

pub(crate) fn parse_task_command_and_enabled(xml: &str) -> Option<(PathBuf, bool)> {
    let raw_cmd = extract_tag_value(xml, "Command")?;
    let cmd = unescape_xml(raw_cmd).trim().trim_matches('"').to_string();
    if cmd.is_empty() {
        return None;
    }
    let settings_enabled = xml
        .find("<Settings>")
        .and_then(|pos| extract_tag_value(&xml[pos..], "Enabled"))
        .map(|v| !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    let trigger_enabled = xml
        .find("<LogonTrigger>")
        .and_then(|pos| extract_tag_value(&xml[pos..], "Enabled"))
        .map(|v| !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    Some((clean_executable_path(Path::new(&cmd)), settings_enabled && trigger_enabled))
}

fn schtasks_path() -> PathBuf {
    env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("System32").join("schtasks.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("schtasks.exe"))
}

pub(crate) fn register_autostart_task(exe_path: &Path) -> Result<(), String> {
    let user_id =
        resolve_current_user_id().ok_or_else(|| String::from("USERNAME env var unavailable"))?;
    let xml = build_autostart_task_xml(exe_path, &user_id);
    let temp_path = env::temp_dir().join(format!(
        "limzshell-autostart-{}-{}.xml",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _guard = TempFileGuard(temp_path.clone());

    fs::write(&temp_path, encode_utf16_le_bom(&xml))
        .map_err(|e| format!("Failed to write temp Task Scheduler XML: {e}"))?;

    let output = Command::new(schtasks_path())
        .args(["/Create", "/TN", AUTOSTART_TASK_NAME, "/XML"])
        .arg(&temp_path)
        .arg("/F")
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()
        .map_err(|e| format!("Failed to run schtasks /Create: {e}"))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = decode_schtasks_output(&output.stderr).trim().to_string();
        let stdout = decode_schtasks_output(&output.stdout).trim().to_string();
        Err(format!(
            "schtasks /Create failed ({}): {} {}",
            output.status, stderr, stdout
        ))
    }
}

pub(crate) fn query_autostart_task() -> Result<Option<(PathBuf, bool)>, String> {
    let output = Command::new(schtasks_path())
        .args(["/Query", "/TN", AUTOSTART_TASK_NAME, "/XML"])
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()
        .map_err(|e| format!("Failed to run schtasks /Query: {e}"))?;

    if !output.status.success() {
        return Ok(None);
    }
    let xml = decode_schtasks_output(&output.stdout);
    Ok(parse_task_command_and_enabled(&xml))
}

pub(crate) fn delete_autostart_task() -> Result<(), String> {
    let output = Command::new(schtasks_path())
        .args(["/Delete", "/TN", AUTOSTART_TASK_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()
        .map_err(|e| format!("Failed to run schtasks /Delete: {e}"))?;

    if output.status.success() {
        return Ok(());
    }
    let combined = format!(
        "{} {}",
        decode_schtasks_output(&output.stderr),
        decode_schtasks_output(&output.stdout)
    )
    .to_ascii_lowercase();
    if combined.contains("cannot find") || combined.contains("does not exist") {
        Ok(())
    } else {
        Err(format!(
            "schtasks /Delete failed ({}): {}",
            output.status,
            combined.trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_autostart_task_xml_uses_pt0s_least_privilege_and_escapes_special_chars() {
        let exe = Path::new(r#"\\?\C:\Apps\R&D <Test>'s "Shell"\limzshell.exe"#);
        let xml = build_autostart_task_xml(exe, r#"DESKTOP\A&B<User>"#);

        assert!(xml.contains("<Delay>PT0S</Delay>"));
        assert!(xml.contains("<RunLevel>LeastPrivilege</RunLevel>"));
        assert!(!xml.contains("HighestAvailable"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"));
        assert!(xml.contains("<Priority>4</Priority>"));
        assert!(xml.contains("<Arguments>--autostart</Arguments>"));
        assert!(xml.contains(r#"<UserId>DESKTOP\A&amp;B&lt;User&gt;</UserId>"#));
        assert!(xml.contains(
            r#"<Command>C:\Apps\R&amp;D &lt;Test&gt;&apos;s &quot;Shell&quot;\limzshell.exe</Command>"#
        ));

        let bom = encode_utf16_le_bom(&xml);
        assert_eq!(&bom[..2], &[0xFF, 0xFE]);
        let decoded = decode_schtasks_output(&bom);
        let (parsed_path, enabled) = parse_task_command_and_enabled(&decoded).unwrap();
        assert_eq!(
            parsed_path,
            PathBuf::from(r#"C:\Apps\R&D <Test>'s "Shell"\limzshell.exe"#)
        );
        assert!(enabled);
    }

    #[test]
    fn parse_task_command_and_enabled_detects_disabled_settings_or_trigger() {
        let disabled = r#"
<Task>
  <Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger></Triggers>
  <Settings><Enabled>false</Enabled></Settings>
  <Actions><Exec><Command>C:\LimzShell\limzshell.exe</Command></Exec></Actions>
</Task>"#;
        let (path, enabled) = parse_task_command_and_enabled(disabled).unwrap();
        assert_eq!(path, PathBuf::from(r"C:\LimzShell\limzshell.exe"));
        assert!(!enabled);
    }
}
