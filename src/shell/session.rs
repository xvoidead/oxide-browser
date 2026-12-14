//! Only the normal profile may produce a snapshot. All writes are serialized.
use super::model::{HISTORY, MAX_MARKS, MAX_TABS, Profile, WindowTab, allowed};
use oxide_browser::{Action, Url};
use std::{
    fmt::Write as _,
    fs,
    io::{self, Read, Write},
    path::Path,
    sync::mpsc,
};

const SIZE: usize = 4 * 1024 * 1024;

pub fn snapshot(profile: &Profile) -> Option<String> {
    if profile.private {
        return None;
    }
    let mut s = format!("oxide1\t{}\n", profile.active);
    for url in &profile.marks {
        writeln!(s, "b\t{url}").ok()?;
    }
    for tab in &profile.tabs {
        let (urls, cursor) = tab.nav.history();
        write!(s, "t\t{cursor}").ok()?;
        for url in urls {
            write!(s, "\t{url}").ok()?;
        }
        s.push('\n');
    }
    Some(s)
}

fn parse_url(input: &str) -> Option<Url> {
    let url = Url::parse(input).ok()?;
    allowed(&url).then_some(url)
}

pub fn restore(profile: &mut Profile, data: &str) -> Option<()> {
    if profile.private || data.len() > SIZE {
        return None;
    }
    let mut lines = data.lines();
    let active = lines
        .next()?
        .strip_prefix("oxide1\t")?
        .parse::<usize>()
        .ok()?;
    let mut marks = vec![];
    let mut tabs = vec![];
    for line in lines {
        let mut fields = line.split('\t');
        match fields.next()? {
            "b" if marks.len() < MAX_MARKS => {
                marks.push(parse_url(fields.next()?)?);
                if fields.next().is_some() {
                    return None;
                }
            }
            "t" if tabs.len() < MAX_TABS => {
                let mut tab = WindowTab::new();
                let cursor = fields.next()?.parse::<usize>().ok()?;
                for (i, s) in fields.enumerate() {
                    if i >= HISTORY {
                        return None;
                    }
                    let url = parse_url(s)?;
                    let req = tab.nav.begin(Action::Open(url.as_str())).ok()??;
                    tab.nav.commit(&req, url).ok()?;
                }
                let last = tab.nav.history().1;
                if cursor > last {
                    return None;
                }
                for _ in cursor..last {
                    let req = tab.nav.begin(Action::Back).ok()??;
                    tab.nav.commit(&req, req.url().clone()).ok()?;
                }
                if let Some(url) = tab.nav.current() {
                    tab.input = url.to_string();
                    tab.sleeping = true;
                }
                tabs.push(tab);
            }
            _ => return None,
        }
    }
    if active >= tabs.len() {
        return None;
    }
    profile.tabs = tabs;
    profile.active = active;
    profile.marks = marks;
    Some(())
}

pub fn read(path: &Path) -> io::Result<String> {
    let mut s = String::new();
    fs::File::open(path)?
        .take(SIZE as u64 + 1)
        .read_to_string(&mut s)?;
    Ok(s)
}

fn write(path: &Path, data: &str) -> io::Result<()> {
    if data.len() > SIZE {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(data.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

pub fn writer(path: &Path, rx: mpsc::Receiver<String>, errors: mpsc::Sender<()>) {
    while let Ok(mut data) = rx.recv() {
        for newer in rx.try_iter() {
            data = newer
        }
        if write(path, &data).is_err() {
            let _ = errors.send(());
        }
    }
}
