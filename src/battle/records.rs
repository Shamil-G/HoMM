//! Рекорды: лучший пройденный уровень сложности по сценариям. Хранятся в текстовом файле
//! (строки `сценарий=Уровень`); уровень записывается по имени, чтобы порядок `LEVELS` мог меняться.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use super::difficulty::LEVELS;

/// Лучший уровень по каждому сценарию: индекс в `LEVELS` (0 — самый трудный).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Records(BTreeMap<String, usize>);

impl Records {
    /// Разбор файла; строки неверного вида и неизвестные уровни пропускаются.
    pub fn parse(text: &str) -> Self {
        let map = text
            .lines()
            .filter_map(|line| {
                let (scenario, name) = line.split_once('=')?;
                let level = LEVELS.iter().position(|l| l.name == name.trim())?;
                let scenario = scenario.trim();
                (!scenario.is_empty()).then(|| (scenario.to_owned(), level))
            })
            .collect();
        Records(map)
    }

    pub fn to_text(&self) -> String {
        self.0.iter().map(|(s, &l)| format!("{s}={}\n", LEVELS[l].name)).collect()
    }

    /// Лучший уровень сценария (индекс в `LEVELS`).
    pub fn best(&self, scenario: &str) -> Option<usize> {
        self.0.get(scenario).copied()
    }

    /// Записывает уровень, если он трудней прежнего рекорда (или рекорда не было). `true` — новый рекорд.
    pub fn update(&mut self, scenario: &str, level: usize) -> bool {
        match self.0.get(scenario) {
            Some(&old) if old <= level => false,
            _ => {
                self.0.insert(scenario.to_owned(), level);
                true
            }
        }
    }

    /// Читает файл; нет файла или он нечитаем — пустые рекорды.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.to_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_harder_level_beats_the_record() {
        let mut r = Records::default();
        assert!(r.update("a", 2)); // первый результат — рекорд
        assert!(!r.update("a", 3)); // легче
        assert!(!r.update("a", 2)); // тот же
        assert!(r.update("a", 0)); // труднее
        assert_eq!(r.best("a"), Some(0));
        assert_eq!(r.best("b"), None);
    }

    #[test]
    fn text_round_trip_and_garbage_is_skipped() {
        let mut r = Records::default();
        r.update("skirmish", 1);
        r.update("mirror", 3);
        assert_eq!(Records::parse(&r.to_text()), r);
        let messy = "skirmish=Expert\nнет равно\n=God\nx=Unknown\n  mirror = Novice \n";
        let p = Records::parse(messy);
        assert_eq!((p.best("skirmish"), p.best("mirror"), p.best("x")), (Some(1), Some(3), None));
    }

    #[test]
    fn file_save_and_load_work_and_missing_file_is_empty() {
        let dir = std::env::temp_dir().join(format!("homm_records_test_{}", std::process::id()));
        let path = dir.join("sub").join("records.txt");
        assert_eq!(Records::load(&path), Records::default());
        let mut r = Records::default();
        r.update("skirmish", 0);
        r.save(&path).unwrap();
        assert_eq!(Records::load(&path), r);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
