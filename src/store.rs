use std::fs::{self, File};
use std::io::{BufReader, BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use tempfile::NamedTempFile;

use crate::model::{Draft, validate_name};

pub struct Store {
    directory: PathBuf,
}

impl Store {
    pub fn open() -> Result<Self> {
        let home = std::env::home_dir()
            .filter(|path| path.is_absolute())
            .context("cannot determine an absolute home directory for the draft store")?;
        Ok(Self {
            directory: home.join(".ashtray"),
        })
    }

    fn path(&self, name: &str) -> Result<PathBuf> {
        validate_name(name)?;
        Ok(self.directory.join(format!("{name}.json")))
    }

    fn open_lock_file(&self) -> Result<File> {
        let path = self.directory.join(".lock");
        File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .with_context(|| format!("open {}", path.display()))
    }

    fn write_lock(&self) -> Result<File> {
        fs::create_dir_all(&self.directory)
            .with_context(|| format!("create {}", self.directory.display()))?;
        let lock = self.open_lock_file()?;
        lock.lock().context("lock the draft store for writing")?;
        Ok(lock)
    }

    pub fn list(&self) -> Result<Vec<String>> {
        let lock = match File::open(self.directory.join(".lock")) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                if !self.directory.try_exists()? {
                    return Ok(Vec::new());
                }
                self.open_lock_file()?
            }
            result => result.context("open the draft store lock")?,
        };
        lock.lock_shared()
            .context("lock the draft store for listing")?;
        let entries = fs::read_dir(&self.directory)
            .with_context(|| format!("list {}", self.directory.display()))?;
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.context("read a draft directory entry")?;
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "json")
                && entry.file_type()?.is_file()
                && let Some(name) = path.file_stem().and_then(|stem| stem.to_str())
                && validate_name(name).is_ok()
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    pub fn create(&self, name: &str) -> Result<()> {
        let path = self.path(name)?;
        let _lock = self.write_lock()?;
        let file = self.prepare(&Draft::default())?;
        match file.persist_noclobber(&path) {
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                bail!("draft '{name}' already exists")
            }
            result => result.with_context(|| format!("create draft '{name}'"))?,
        };
        Ok(())
    }

    pub fn set_json(&self, name: &str, json: &str) -> Result<()> {
        let path = self.path(name)?;
        let draft: Draft = serde_json::from_str(json).context("read draft JSON")?;
        draft
            .validate()
            .with_context(|| format!("invalid draft '{name}'"))?;
        let _lock = self.write_lock()?;
        self.prepare_file(|file| file.write_all(json.as_bytes()).context("write the draft"))?
            .persist(path)
            .with_context(|| format!("save draft '{name}'"))?;
        Ok(())
    }

    pub fn load(&self, name: &str) -> Result<Draft> {
        let path = self.path(name)?;
        let file = match File::open(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => bail!("draft '{name}' does not exist"),
            result => result.with_context(|| format!("open {}", path.display()))?,
        };
        let draft: Draft = serde_json::from_reader(BufReader::new(file))
            .with_context(|| format!("read draft from {}", path.display()))?;
        draft
            .validate()
            .with_context(|| format!("invalid draft '{name}'"))?;
        Ok(draft)
    }

    pub fn update<T>(&self, name: &str, edit: impl FnOnce(&mut Draft) -> Result<T>) -> Result<T> {
        let path = self.path(name)?;
        let _lock = self.write_lock()?;
        let mut draft = self.load(name)?;
        let result = edit(&mut draft)?;
        self.prepare(&draft)?
            .persist(&path)
            .with_context(|| format!("save draft '{name}'"))?;
        Ok(result)
    }

    fn prepare(&self, draft: &Draft) -> Result<NamedTempFile> {
        draft.validate()?;
        self.prepare_file(|file| {
            let mut writer = BufWriter::new(file);
            serde_json::to_writer_pretty(&mut writer, draft).context("write the draft")?;
            writer
                .write_all(b"\n")
                .context("finish writing the draft")?;
            writer.flush().context("flush the draft file")
        })
    }

    // The temporary file lives beside its destination so the rename is atomic.
    fn prepare_file(&self, write: impl FnOnce(&mut File) -> Result<()>) -> Result<NamedTempFile> {
        let mut file = NamedTempFile::new_in(&self.directory).context("create a draft file")?;
        write(file.as_file_mut())?;
        file.as_file().sync_all().context("sync the draft file")?;
        Ok(file)
    }

    pub fn rename(&self, old: &str, new: &str) -> Result<()> {
        let source = self.path(old)?;
        let target = self.path(new)?;
        let _lock = self.write_lock()?;
        ensure!(source.is_file(), "draft '{old}' does not exist");
        ensure!(!entry_exists(&target)?, "draft '{new}' already exists");
        fs::rename(source, target).with_context(|| format!("rename draft '{old}' to '{new}'"))
    }

    pub fn delete(&self, name: &str) -> Result<()> {
        let path = self.path(name)?;
        let _lock = self.write_lock()?;
        match fs::remove_file(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => bail!("draft '{name}' does not exist"),
            result => result.with_context(|| format!("delete draft '{name}'")),
        }
    }
}

fn entry_exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("inspect {}", path.display())),
    }
}
