use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use super::{Layout, MAX_LAYOUTS, Outcome, Summary, valid_layouts};

const MAX_BYTES: u64 = 1024 * 1024;
// Single-instance settings can still receive concurrent webview commands.
static WRITE_LOCK: Mutex<()> = Mutex::new(());

pub(super) struct Store(PathBuf);

impl Store {
    pub(super) fn new(file: PathBuf) -> Self {
        Self(file)
    }

    pub(super) fn local() -> Self {
        Self::new(muelle_config::default_path().with_file_name("spaces.json"))
    }

    pub(super) fn read(&self) -> Outcome<Vec<Layout>> {
        let file = match File::open(&self.0) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err("storage"),
        };
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "storage")?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("storage");
        }
        let layouts: Vec<Layout> = serde_json::from_slice(&bytes).map_err(|_| "storage")?;
        valid_layouts(&layouts).then_some(layouts).ok_or("storage")
    }

    fn write(&self, layouts: &[Layout]) -> Outcome<Vec<Summary>> {
        if !valid_layouts(layouts) {
            return Err("storage");
        }
        let bytes = serde_json::to_vec(layouts).map_err(|_| "storage")?;
        let parent = self.0.parent().ok_or("storage")?;
        fs::create_dir_all(parent).map_err(|_| "storage")?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "storage")?;
        let path = self.0.with_extension(format!("{}.tmp", stamp.as_nanos()));
        let mut temp = File::create_new(&path).map_err(|_| "storage")?;
        let saved = temp.write_all(&bytes).and_then(|_| temp.sync_all());
        drop(temp);
        if saved.and_then(|_| fs::rename(&path, &self.0)).is_err() {
            let _ = fs::remove_file(&path);
            return Err("storage");
        }
        Ok(summaries(layouts))
    }

    pub(super) fn summaries(&self) -> Outcome<Vec<Summary>> {
        Ok(summaries(&self.read()?))
    }

    pub(super) fn add(&self, item: Layout) -> Outcome<Vec<Summary>> {
        let _guard = WRITE_LOCK.lock().map_err(|_| "storage")?;
        let layouts = self.read()?;
        let name = item.name.to_lowercase();
        if layouts.iter().any(|l| l.name.to_lowercase() == name) {
            return Err("duplicate");
        }
        if layouts.len() == MAX_LAYOUTS {
            return Err("limit");
        }
        let next: Vec<_> = std::iter::once(item).chain(layouts).collect();
        self.write(&next)
    }

    pub(super) fn remove(&self, name: &str) -> Outcome<Vec<Summary>> {
        let _guard = WRITE_LOCK.lock().map_err(|_| "storage")?;
        let layouts = self.read()?;
        let count = layouts.len();
        let next: Vec<_> = layouts.into_iter().filter(|l| l.name != name).collect();
        if next.len() == count {
            return Err("missing");
        }
        self.write(&next)
    }
}

fn summaries(layouts: &[Layout]) -> Vec<Summary> {
    layouts
        .iter()
        .map(|layout| Summary {
            name: layout.name.clone(),
            count: layout.windows.len(),
        })
        .collect()
}
