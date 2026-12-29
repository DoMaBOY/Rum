use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

static SESSION_START: LazyLock<Mutex<Option<(u32, u64)>>> = LazyLock::new(|| Mutex::new(None));

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum TravelMode {
    OnFoot,
    Driving,
    Flying,
    Boating,
}

impl TravelMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::OnFoot => "On foot",
            Self::Driving => "Driving",
            Self::Flying => "Flying",
            Self::Boating => "Boating",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ScreenState {
    Frontend,
    Loading,
    InWorld,
    Paused,
    MapOrMenu,
    Cutscene,
    Shop,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameSnapshot {
    pub pid: u32,
    pub started_at: u64,
    pub telemetry_available: bool,
    pub screen: ScreenState,
    #[allow(dead_code)]
    pub sys_paused: bool,
    pub on_mission: bool,
    pub travel: TravelMode,
    pub coords: Option<[f32; 3]>,
    pub region: Option<String>,
    pub parent_region: Option<String>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
pub struct RegionTable {
    #[serde(skip)]
    path: PathBuf,
    #[serde(skip)]
    last_modified: Option<SystemTime>,
    pub regions: HashMap<String, String>,
}

impl RegionTable {
    pub fn new(base_path: &Path) -> Self {
        let path = base_path.join("discord-regions.json");
        let mut table = Self {
            path,
            last_modified: None,
            regions: HashMap::new(),
        };
        table.reload_if_changed();
        table
    }

    pub fn reload_if_changed(&mut self) {
        if let Ok(meta) = fs::metadata(&self.path)
            && let Ok(mod_time) = meta.modified()
            && self.last_modified.is_none_or(|t| t < mod_time)
        {
            if let Ok(bytes) = fs::read(&self.path)
                && let Ok(parsed) = serde_json::from_slice::<HashMap<String, String>>(&bytes)
            {
                self.regions = parsed;
            }
            self.last_modified = Some(mod_time);
        }
    }

    #[allow(dead_code)]
    pub fn lookup(&self, key: &str) -> Option<String> {
        self.regions.get(key).cloned()
    }
}

fn stable_start_for_pid(pid: u32) -> u64 {
    let mut slot = SESSION_START.lock().unwrap();
    if let Some((cached_pid, started_at)) = *slot
        && cached_pid == pid
    {
        return started_at;
    }
    let started_at = now_unix_secs();
    *slot = Some((pid, started_at));
    started_at
}

/// Samples the running process state and produces a telemetry snapshot.
pub fn sample(child_pid: Option<u32>, _regions: Option<&RegionTable>) -> Option<GameSnapshot> {
    let Some(pid) = child_pid.filter(|&p| p != 0) else {
        *SESSION_START.lock().unwrap() = None;
        return None;
    };

    let started_at = stable_start_for_pid(pid);

    // Replace with live memory telemetry when available; keep telemetry_available = false
    // until real in-game state is read so Discord displays an honest generic status.
    Some(GameSnapshot {
        pid,
        started_at,
        telemetry_available: false,
        screen: ScreenState::InWorld,
        sys_paused: false,
        on_mission: false,
        travel: TravelMode::OnFoot,
        coords: None,
        region: None,
        parent_region: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_preserves_started_at_across_polls_for_same_pid() {
        assert!(sample(None, None).is_none());
        let first = sample(Some(4242), None).unwrap();
        let second = sample(Some(4242), None).unwrap();
        assert_eq!(first.started_at, second.started_at);
        assert!(sample(None, None).is_none());
    }
}