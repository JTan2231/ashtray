use std::fs::{self, File};
use std::io::{BufReader, BufWriter, ErrorKind, Write};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use tempfile::NamedTempFile;

use crate::model::{Matrix, validate_name};

pub struct Store<D> {
    directory: PathBuf,
    document: PhantomData<D>,
}

impl<D: Matrix> Store<D> {
    pub fn open() -> Result<Self> {
        let home = std::env::home_dir()
            .filter(|path| path.is_absolute())
            .context("cannot determine an absolute home directory for the Ashtray store")?;
        Ok(Self {
            directory: home.join(".ashtray").join(D::STORE_DIRECTORY),
            document: PhantomData,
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
        lock.lock().context("lock the store for writing")?;
        Ok(lock)
    }

    pub fn list(&self) -> Result<Vec<String>> {
        let _lock = match File::open(self.directory.join(".lock")) {
            Ok(lock) => {
                lock.lock_shared().context("lock the store for listing")?;
                Some(lock)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e).context("open the store lock"),
        };
        let entries = match fs::read_dir(&self.directory) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            result => result.with_context(|| format!("list {}", self.directory.display()))?,
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.context("read a store directory entry")?;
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
        let file = self.prepare(&D::default())?;
        match file.persist_noclobber(&path) {
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                bail!("{} '{name}' already exists", D::NAME)
            }
            result => result.with_context(|| format!("create {} '{name}'", D::NAME))?,
        };
        Ok(())
    }

    pub fn set_json(&self, name: &str, json: &str) -> Result<()> {
        let path = self.path(name)?;
        let document: D =
            serde_json::from_str(json).with_context(|| format!("read {} JSON", D::NAME))?;
        document
            .validate()
            .with_context(|| format!("invalid {} '{name}'", D::NAME))?;
        let _lock = self.write_lock()?;
        self.prepare_file(|file| {
            file.write_all(json.as_bytes())
                .context("write the document")
        })?
        .persist(path)
        .with_context(|| format!("save {} '{name}'", D::NAME))?;
        Ok(())
    }

    pub fn load(&self, name: &str) -> Result<D> {
        let path = self.path(name)?;
        let file = match File::open(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                bail!("{} '{name}' does not exist", D::NAME)
            }
            result => result.with_context(|| format!("open {}", path.display()))?,
        };
        let document: D = serde_json::from_reader(BufReader::new(file))
            .with_context(|| format!("read {} from {}", D::NAME, path.display()))?;
        document
            .validate()
            .with_context(|| format!("invalid {} '{name}'", D::NAME))?;
        Ok(document)
    }

    pub fn update<T>(&self, name: &str, edit: impl FnOnce(&mut D) -> Result<T>) -> Result<T> {
        let path = self.path(name)?;
        let _lock = self.write_lock()?;
        let mut document = self.load(name)?;
        let result = edit(&mut document)?;
        self.prepare(&document)?
            .persist(&path)
            .with_context(|| format!("save {} '{name}'", D::NAME))?;
        Ok(result)
    }

    fn prepare(&self, document: &D) -> Result<NamedTempFile> {
        document.validate()?;
        self.prepare_file(|file| {
            let mut writer = BufWriter::new(file);
            serde_json::to_writer_pretty(&mut writer, document).context("write the document")?;
            writer
                .write_all(b"\n")
                .context("finish writing the document")?;
            writer.flush().context("flush the document file")
        })
    }

    // The temporary file lives beside its destination so the rename is atomic.
    fn prepare_file(&self, write: impl FnOnce(&mut File) -> Result<()>) -> Result<NamedTempFile> {
        let mut file = NamedTempFile::new_in(&self.directory).context("create a document file")?;
        write(file.as_file_mut())?;
        file.as_file()
            .sync_all()
            .context("sync the document file")?;
        Ok(file)
    }

    pub fn rename(&self, old: &str, new: &str) -> Result<()> {
        let source = self.path(old)?;
        let target = self.path(new)?;
        let _lock = self.write_lock()?;
        ensure!(source.is_file(), "{} '{old}' does not exist", D::NAME);
        ensure!(
            !entry_exists(&target)?,
            "{} '{new}' already exists",
            D::NAME
        );
        fs::rename(source, target).with_context(|| format!("rename {} '{old}' to '{new}'", D::NAME))
    }

    pub fn delete(&self, name: &str) -> Result<()> {
        let path = self.path(name)?;
        let _lock = self.write_lock()?;
        match fs::remove_file(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                bail!("{} '{name}' does not exist", D::NAME)
            }
            result => result.with_context(|| format!("delete {} '{name}'", D::NAME)),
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
