use quick_xml::{events::Event, Reader};
use std::io::{Cursor, Read, Write};

const MAX_BYTES: u64 = 50 * 1024 * 1024;

fn docx(bytes: &[u8]) -> Option<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let document = archive.by_name("word/document.xml").ok()?;
    if document.size() > MAX_BYTES {
        return None;
    }
    let mut xml = Vec::new();
    document.take(MAX_BYTES + 1).read_to_end(&mut xml).ok()?;
    if xml.len() as u64 > MAX_BYTES {
        return None;
    }
    let mut reader = Reader::from_reader(xml.as_slice());
    let mut text = String::new();
    let mut in_text = false;
    let mut depth = 0usize;
    let mut document = false;
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) => {
                if depth == 0 {
                    if document || tag.name().as_ref() != "w:document" {
                        return None;
                    }
                    document = true;
                }
                depth += 1;
                in_text = tag.name().as_ref() == "w:t";
            }
            Event::End(tag) => {
                depth = depth.checked_sub(1)?;
                in_text = false;
                if tag.name().as_ref() == "w:p" {
                    text.push('\n');
                }
            }
            Event::Empty(tag) if tag.name().as_ref() == "w:tab" => text.push('\t'),
            Event::Empty(tag) if tag.name().as_ref() == "w:br" => text.push('\n'),
            Event::Text(value) if in_text => text.push_str(&value.xml10_content()),
            Event::GeneralRef(value) if in_text => {
                let symbol = match value.as_ref() {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    _ => value.resolve_char_ref().ok()??,
                };
                text.push(symbol);
            }
            Event::DocType(_) => return None,
            Event::Eof => return (document && depth == 0).then_some(text),
            _ => {}
        }
    }
}

fn parse(kind: &str, bytes: &[u8]) -> Option<String> {
    match kind {
        "docx" => docx(bytes),
        "pdf" => pdf_extract::extract_text_from_mem(bytes).ok(),
        _ => None,
    }
}

// The worker receives bytes only. It never accepts a file name or a command.
pub(crate) fn worker(kind: &str) -> bool {
    let mut bytes = Vec::new();
    if std::io::stdin()
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 > MAX_BYTES
    {
        return false;
    }
    let Some(text) = parse(kind, &bytes) else {
        return false;
    };
    text.len() as u64 <= MAX_BYTES && std::io::stdout().write_all(text.as_bytes()).is_ok()
}

pub(super) fn text(kind: &str, bytes: Vec<u8>, grant: &super::Grant) -> Option<String> {
    if !matches!(kind, "pdf" | "docx") {
        return String::from_utf8(bytes)
            .ok()
            .map(|s| s.trim_start_matches('\u{feff}').to_owned());
    }
    #[cfg(test)]
    {
        let _ = grant;
        parse(kind, &bytes)
    }
    #[cfg(not(test))]
    {
        use std::os::windows::process::CommandExt;
        use std::{
            process::{Command, Stdio},
            thread,
            time::{Duration, Instant},
        };
        let mut child = Command::new(std::env::current_exe().ok()?)
            .args(["--extract", kind])
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut input = child.stdin.take()?;
        let output = child.stdout.take()?;
        let send = thread::spawn(move || input.write_all(&bytes));
        let receive = thread::spawn(move || {
            let mut data = Vec::new();
            output.take(MAX_BYTES + 1).read_to_end(&mut data).ok()?;
            if data.len() as u64 > MAX_BYTES {
                return None;
            }
            String::from_utf8(data).ok()
        });
        let start = Instant::now();
        let success = loop {
            if grant.active().is_err() || start.elapsed() > Duration::from_secs(20) {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) => thread::sleep(Duration::from_millis(20)),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
            }
        };
        send.join().ok()?.ok()?;
        let result = receive.join().ok()?;
        if success {
            result
        } else {
            None
        }
    }
}
