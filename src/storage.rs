//! The plugin's files: writing the defaults, reading them and saving the resets in the
//! background without ever leaving a half-written file. The only module that touches the disk.
//! What players have claimed is not here: it lives in their own data.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

/// The biggest file that is read.
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const RESETS: &str = "resets.txt";

/// The plugin's folder and the thread that saves into it.
pub struct Storage {
    dir: PathBuf,
    writer: Mutex<Option<(Sender<String>, JoinHandle<()>)>>,
}

fn read(path: &Path) -> Result<Option<String>, String> {
    let size = match fs::metadata(path) {
        Ok(meta) => meta.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    if size > MAX_BYTES {
        return Err(format!("{} is too big ({size} bytes)", path.display()));
    }
    fs::read_to_string(path).map(Some).map_err(|e| format!("{}: {e}", path.display()))
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    let mut file = fs::File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(&temporary, path)
}

impl Storage {
    /// Storage in `dir`.
    #[must_use]
    pub fn new(dir: PathBuf) -> Storage {
        Storage { dir, writer: Mutex::new(None) }
    }

    /// Writes what a new installation lacks.
    pub fn write_defaults(&self) -> Result<(), String> {
        let mut files: Vec<(PathBuf, &str)> =
            vec![(self.dir.join("config.yml"), include_str!("../defaults/config.yml"))];
        for (language, text) in crate::lang::BUILT_IN {
            files.push((self.dir.join("lang").join(format!("{language}.yml")), text));
        }
        for (path, text) in files {
            if !path.exists() {
                write_atomic(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            }
        }
        Ok(())
    }

    /// `config.yml`.
    pub fn config(&self) -> Result<String, String> {
        Ok(read(&self.dir.join("config.yml"))?.unwrap_or_default())
    }

    /// The server's language files as code and content.
    pub fn languages(&self, problems: &mut Vec<String>) -> Vec<(String, String)> {
        let Ok(entries) = fs::read_dir(self.dir.join("lang")) else {
            return Vec::new();
        };
        let mut files = Vec::new();
        for path in entries.flatten().map(|e| e.path()) {
            let code = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
            let yml = path.extension().is_some_and(|x| x == "yml");
            if !yml || !code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                continue;
            }
            match read(&path) {
                Ok(text) => files.extend(text.map(|text| (code, text))),
                Err(e) => problems.push(e),
            }
        }
        files.sort();
        files
    }

    /// The resets; empty when there are none yet. A file that exists but cannot be read is an
    /// error, so that it is never overwritten with nothing.
    pub fn resets(&self) -> Result<String, String> {
        Ok(read(&self.dir.join(RESETS))?.unwrap_or_default())
    }

    /// Copies the resets file aside and returns the copy's name.
    pub fn keep_resets(&self, stamp: u64) -> Result<String, String> {
        let name = format!("{RESETS}.{stamp}.bak");
        fs::copy(self.dir.join(RESETS), self.dir.join(&name))
            .map_err(|e| format!("cannot keep a copy of {RESETS}: {e}"))?;
        Ok(name)
    }

    /// Saves the resets in the background; the last content given wins.
    pub fn save_resets(&self, text: String) {
        let Ok(mut writer) = self.writer.lock() else {
            return;
        };
        if writer.is_none() {
            let path = self.dir.join(RESETS);
            let (sender, jobs) = channel::<String>();
            let thread = std::thread::spawn(move || {
                while let Ok(text) = jobs.recv() {
                    if let Err(e) = write_atomic(&path, &text) {
                        soulshale_plugin::error!("cannot save {}: {e}", path.display());
                    }
                }
            });
            *writer = Some((sender, thread));
        }
        if let Some((sender, _)) = writer.as_ref()
            && sender.send(text).is_err()
        {
            soulshale_plugin::error!("the writer thread is gone, {RESETS} is not saved");
        }
    }

    /// Waits until everything is written.
    pub fn flush(&self) {
        let writer = self.writer.lock().ok().and_then(|mut w| w.take());
        if let Some((sender, thread)) = writer {
            drop(sender);
            if thread.join().is_err() {
                soulshale_plugin::error!("the writer thread failed");
            }
        }
    }
}
