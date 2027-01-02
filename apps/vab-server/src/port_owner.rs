const UNKNOWN: &str = "một chương trình khác";

pub fn describe(port: u16) -> String {
    if !cfg!(windows) {
        return UNKNOWN.into();
    }
    let Some(pid) = run("netstat", &["-ano"]).and_then(|t| listening_pid(&t, port)) else {
        return UNKNOWN.into();
    };
    let filter = format!("PID eq {pid}");
    match run("tasklist", &["/FI", &filter, "/FO", "CSV", "/NH"]).and_then(|t| image_name(&t)) {
        Some(name) => format!("chương trình \"{name}\" (PID {pid})"),
        None => format!("một chương trình khác (PID {pid})"),
    }
}

fn run(program: &str, args: &[&str]) -> Option<String> {
    let mut c = std::process::Command::new(program);
    c.args(args).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn listening_pid(netstat: &str, port: u16) -> Option<u32> {
    let want = format!(":{port}");
    netstat.lines().find_map(|line| {
        let f: Vec<&str> = line.split_whitespace().collect();
        match f.as_slice() {
            ["TCP", local, "0.0.0.0:0" | "[::]:0", .., pid] if local.ends_with(&want) => {
                pid.parse().ok()
            }
            _ => None,
        }
    })
}

fn image_name(csv: &str) -> Option<String> {
    let name = csv.trim_start().strip_prefix('"')?.split('"').next()?;
    (!name.is_empty() && name.len() <= 100).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_listening_process_from_netstat_and_tasklist() {
        let netstat = "  Proto  Local Address   Foreign Address   State      PID\r\n\
  TCP    192.168.1.10:2945   192.168.1.11:5000   ESTABLISHED   7\r\n\
  TCP    0.0.0.0:12945       0.0.0.0:0           LISTENING     8\r\n\
  TCP    0.0.0.0:2945        0.0.0.0:0           LISTENING     4321\r\n";
        assert_eq!(listening_pid(netstat, 2945), Some(4321));
        assert_eq!(listening_pid(netstat, 80), None);
        assert_eq!(
            image_name("\"abc.exe\",\"4321\",\"Console\",\"1\",\"10,000 K\"\r\n").as_deref(),
            Some("abc.exe")
        );
        assert_eq!(image_name("INFO: No tasks are running."), None);
    }
}
