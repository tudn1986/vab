pub(crate) fn repo_file(path: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

pub(crate) fn lines(path: &str) -> Vec<String> {
    repo_file(path)
        .lines()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

#[test]
fn sec_006_022_the_container_is_limited() {
    let c = lines("docker-compose.yml");
    for want in [
        "restart: unless-stopped",
        "read_only: true",
        "- no-new-privileges:true",
        "- ALL",
    ] {
        assert!(c.iter().any(|l| l == want), "thiếu {want}");
    }
    for want in ["cap_drop:", "tmpfs:", "mem_limit:"] {
        assert!(c.iter().any(|l| l.starts_with(want)), "thiếu {want}");
    }
}
