use crate::CaConfig;
const BEGIN: &str = "# BEGIN workshop";
const END: &str = "# END workshop";
fn strip(input: &str) -> String {
    let mut out = String::new();
    let mut block = None;
    for (offset, line) in input.split_inclusive('\n').scan(0, |n, line| {
        let start = *n;
        *n += line.len();
        Some((start, line))
    }) {
        match (line.trim(), block) {
            (BEGIN, None) => block = Some(offset),
            (END, Some(_)) => block = None,
            (_, None) => out.push_str(line),
            _ => {}
        }
    }
    if let Some(start) = block {
        out.push_str(&input[start..])
    }
    out
}
fn block(body: &str) -> String {
    format!("{BEGIN}\n{body}\n{END}\n")
}
pub fn apply_hosts_block(input: &str, c: &CaConfig) -> String {
    let mut text = block(&format!("{} {}", c.ip, c.host));
    text.push_str(&strip(input));
    text
}
pub fn remove_hosts_block(input: &str) -> String {
    strip(input)
}
pub fn pf_anchor(c: &CaConfig) -> String {
    format!(
        "rdr pass on lo0 inet proto tcp from any to {} port 443 -> {} port {}\n",
        c.ip, c.ip, c.port
    )
}
pub fn apply_pf_block(input: &str) -> String {
    let mut text = strip(input);
    let insert = text
        .split_inclusive('\n')
        .take_while(|line| {
            !matches!(
                line.split_whitespace().next(),
                Some("dummynet-anchor" | "anchor" | "pass" | "block" | "load" | "match")
            )
        })
        .map(str::len)
        .sum::<usize>();
    let offset = if insert == text.len() && !text.ends_with('\n') {
        text.rfind('\n').map_or(0, |i| i + 1)
    } else {
        insert
    };
    text.insert_str(
        offset,
        &block(
            r#"rdr-anchor "workshop"
load anchor "workshop" from "/etc/pf.anchors/workshop""#,
        ),
    );
    text
}
pub fn remove_pf_block(input: &str) -> String {
    strip(input)
}
fn plist(label: &str, args: &[&str], keep: bool, extra: &str) -> String {
    let mut xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>{label}</string>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><{keep}/>
<key>ProgramArguments</key><array>
"#
    );
    for arg in args {
        let escaped = arg
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        xml.push_str(&format!("<string>{escaped}</string>\n"));
    }
    xml.push_str("</array>");
    xml.push_str(extra);
    xml.push_str("</dict></plist>\n");
    xml
}
pub fn launch_daemon(c: &CaConfig) -> String {
    let script = format!(
        "/sbin/ifconfig lo0 alias {} up && /sbin/pfctl -E -f /etc/pf.conf",
        c.ip
    );
    plist(
        "work.perish.workshop.network",
        &["/bin/sh", "-c", &script],
        false,
        "",
    )
}
pub fn launch_agent(binary: &str, c: &CaConfig) -> String {
    plist(
        "work.perish.workshopd",
        &[binary, "--listen", &format!("{}:{}", c.ip, c.port)],
        true,
        "<key>AssociatedBundleIdentifiers</key><array><string>work.perish.workshopd</string></array>",
    )
}
