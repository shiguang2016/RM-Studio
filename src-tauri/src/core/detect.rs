use crate::core::model::GameEngine;
use std::path::Path;

pub fn detect_engine(root: &Path) -> GameEngine {
    // Official MV and MZ source projects can share package.json, root-level data/
    // and js/. Explicit project markers must take precedence over layout fallbacks.
    for (marker, engine) in [
        ("Game.rmmzproject", GameEngine::Mz),
        ("Game.rpgproject", GameEngine::Mv),
        ("Game.rvproj2", GameEngine::Vxace),
        ("Game.rvproj", GameEngine::Vx),
        ("Game.rxproj", GameEngine::Xp),
    ] {
        if root.join(marker).is_file() {
            return engine;
        }
    }
    let www = root.join("www");
    if www.is_dir() && root.join("game.rmmzproject").is_file() {
        return GameEngine::Mz;
    }
    if root.join("package.json").is_file() && www.is_dir() {
        return GameEngine::Mv;
    }
    if root.join("data/System.json").is_file() && !www.exists() {
        return GameEngine::Mz;
    }
    if root.join("www/data/System.json").is_file() {
        return GameEngine::Mv;
    }
    if root.join("Game.ini").is_file() {
        if root.join("Game.rgss3a").is_file() {
            return GameEngine::Vxace;
        }
        if root.join("Game.rgss2a").is_file() {
            return GameEngine::Vx;
        }
        if root.join("Game.rgssad").is_file() {
            return GameEngine::Xp;
        }
    }

    GameEngine::Unknown
}

pub fn detect_engine_from_archive(ext: &str) -> GameEngine {
    match ext {
        "rgssad" => GameEngine::Xp,
        "rgss2a" => GameEngine::Vx,
        "rgss3a" => GameEngine::Vxace,
        _ => GameEngine::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn recognizes_all_engine_markers() {
        let cases = [
            ("Game.rpgproject", GameEngine::Mv),
            ("Game.rmmzproject", GameEngine::Mz),
            ("Game.rxproj", GameEngine::Xp),
            ("Game.rvproj", GameEngine::Vx),
            ("Game.rvproj2", GameEngine::Vxace),
        ];
        for (marker, expected) in cases {
            let dir = tempfile::tempdir().unwrap();
            fs::write(dir.path().join(marker), []).unwrap();
            assert_eq!(detect_engine(dir.path()), expected);
        }
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(detect_engine(dir.path()), GameEngine::Unknown);
    }

    #[test]
    fn recognizes_mv_and_mz_www_projects() {
        for (project, engine) in [
            ("Game.rpgproject", GameEngine::Mv),
            ("game.rmmzproject", GameEngine::Mz),
        ] {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir(dir.path().join("www")).unwrap();
            fs::write(dir.path().join(project), []).unwrap();
            assert_eq!(detect_engine(dir.path()), engine);
        }
    }

    #[test]
    fn source_project_markers_override_shared_package_and_root_data_layout() {
        for (marker, expected) in [
            ("Game.rpgproject", GameEngine::Mv),
            ("Game.rmmzproject", GameEngine::Mz),
        ] {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir(dir.path().join("data")).unwrap();
            fs::create_dir(dir.path().join("js")).unwrap();
            fs::write(dir.path().join("package.json"), b"{}").unwrap();
            fs::write(dir.path().join("data/System.json"), b"{}").unwrap();
            fs::write(dir.path().join(marker), []).unwrap();
            assert_eq!(detect_engine(dir.path()), expected);
        }
    }
}
