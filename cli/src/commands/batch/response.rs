use super::{Mark, fingerprint, response_mark};
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub struct Response {
    pub path: PathBuf,
    pub before: Option<SystemTime>,
    pub mark: Mark,
    pub opened: bool,
}

impl Response {
    pub fn refresh(&mut self, newest_input: Option<SystemTime>, generating: bool) {
        let current = fingerprint(&self.path).map(|(modified, _)| modified);

        if generating && (current.is_none() || current == self.before) {
            self.mark = Mark::Working;
            return;
        }

        self.mark = match current {
            None => Mark::Execute,
            Some(modified) if newest_input.is_some_and(|input| input > modified) => Mark::Refresh,
            Some(_) => Self::read_mark(&self.path).unwrap_or(if generating {
                Mark::Working
            } else {
                Mark::Error
            }),
        };
    }

    pub fn new(path: PathBuf, newest_input: Option<SystemTime>) -> Self {
        let current = fingerprint(&path);
        let saved_mark = Self::read_mark(&path);

        let mark = match current {
            None => Mark::Execute,
            Some((modified, _)) if newest_input.is_some_and(|input| input > modified) => {
                Mark::Refresh
            }
            Some(_) => saved_mark.unwrap_or(Mark::Error),
        };

        Self {
            path,
            before: None,
            mark,
            opened: false,
        }
    }

    fn read_mark(path: &Path) -> Option<Mark> {
        let contents = fs::read_to_string(path).ok()?;
        response_mark(&contents)
    }
}
