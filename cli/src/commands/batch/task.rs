use super::{Kind, Mark, Response, fingerprint, responses_mark};
use std::{path::PathBuf, time::SystemTime};

pub struct Task {
    pub path: PathBuf,
    pub command: String,
    pub kind: Kind,
    pub repairs: Vec<String>,
    pub inputs: Vec<(PathBuf, bool)>,
    pub responses: Vec<Response>,
    pub mark: Mark,
    pub error: Option<String>,
}

impl Task {
    pub fn update_from_plan(&mut self, updated: Option<&Self>) {
        if self.mark == Mark::Working {
            if let Some(updated) = updated {
                if updated.kind != Kind::Repair {
                    self.inputs.clone_from(&updated.inputs);
                }
            }

            self.refresh(false);
            return;
        }

        let Some(updated) = updated else {
            let failed = self.error.is_some();
            if self.kind == Kind::Repair {
                self.command.clear();
            }
            self.kind = Kind::Ok;
            self.mark = if failed { Mark::Error } else { Mark::Ok };
            self.repairs.clear();
            self.inputs.clear();
            self.responses.clear();
            return;
        };

        self.kind = updated.kind;
        self.command.clone_from(&updated.command);

        let failed = self.error.is_some();

        self.mark = if failed { Mark::Error } else { updated.mark };
        self.repairs.clone_from(&updated.repairs);
        self.inputs.clone_from(&updated.inputs);

        let previous = std::mem::take(&mut self.responses);

        self.responses = updated
            .responses
            .iter()
            .map(|response| {
                let previous = previous
                    .iter()
                    .find(|previous| previous.path == response.path);

                let mark = if failed && matches!(response.mark, Mark::Execute | Mark::Refresh) {
                    Mark::Error
                } else {
                    response.mark
                };

                Response {
                    path: response.path.clone(),
                    before: previous.and_then(|response| response.before),
                    mark,
                    opened: previous.is_some_and(|response| response.opened),
                }
            })
            .collect();
    }

    pub fn new(
        path: PathBuf,
        command: String,
        kind: Kind,
        paths: Vec<PathBuf>,
        repairs: Vec<String>,
        inputs: Vec<(PathBuf, bool)>,
    ) -> Self {
        let newest_input = inputs
            .iter()
            .filter_map(|(path, _)| fingerprint(path))
            .map(|(modified, _)| modified)
            .max();

        let responses: Vec<Response> = paths
            .into_iter()
            .map(|path| Response::new(path, newest_input))
            .collect();

        let mark = match kind {
            Kind::Repair => Mark::Repair,
            Kind::Execute => Mark::Execute,
            Kind::Ok => Mark::Ok,
            Kind::Review => responses_mark(&responses),
        };

        Self {
            path,
            command,
            kind,
            repairs,
            inputs,
            responses,
            mark,
            error: None,
        }
    }

    pub fn priority(&self) -> u8 {
        if self.kind == Kind::Repair {
            return if self
                .repairs
                .iter()
                .any(|repair| repair.starts_with("[invalid]"))
            {
                0
            } else {
                1
            };
        }

        if self.kind == Kind::Ok {
            return 8;
        }

        let priority = match self.command.as_str() {
            "flag" => 2,
            "code" => 4,
            "refactor" => 6,
            _ => unreachable!("only supported commands are planned"),
        };

        priority + u8::from(self.kind == Kind::Execute)
    }

    pub fn fail<Message: Into<String>>(&mut self, error: Message) {
        self.mark = Mark::Error;
        self.error = Some(error.into());

        for response in &mut self.responses {
            if response.mark == Mark::Working {
                response.mark = Mark::Error;
            }
        }
    }

    pub fn refresh(&mut self, finished: bool) {
        let generating = !finished && self.kind == Kind::Execute;

        let oldest_response = self
            .responses
            .iter()
            .filter_map(|response| fingerprint(&response.path))
            .map(|(modified, _)| modified)
            .min();

        let mut newest_input: Option<SystemTime> = None;

        for (input, updated) in &mut self.inputs {
            let modified = fingerprint(input).map(|(modified, _)| modified);

            *updated = modified
                .zip(oldest_response)
                .is_some_and(|(input, response)| input > response);

            newest_input = newest_input.max(modified);
        }

        for response in &mut self.responses {
            response.refresh(newest_input, generating);
        }

        if finished {
            self.mark = responses_mark(&self.responses);
        }
    }
}
