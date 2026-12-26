//! The rows of a group as the module's kinds of import read them (milestone M8, tasks 9a and 9b).

use ledger_gate::module::cells::{cents, day, time};
use ledger_gate::module::{ImportGroup, ImportMapping, RowFault, RowPlan};
use serde_json::Value;

/// A group with the mapping it is read by.
#[derive(Clone, Copy)]
pub(crate) struct Cells<'a> {
    pub(crate) group: &'a ImportGroup,
    pub(crate) mapping: &'a ImportMapping,
}

/// Why a group becomes no command: a fault of the file; one a person is asked about too, with the figures it is asked by; or
/// nothing to book and nothing wrong.
pub(crate) enum Stop {
    Fault(&'static str, String),
    Ask(&'static str, String, Value),
    Skip(String),
}

/// A fault of a group, by its field.
pub(crate) fn fault(field: &str, why: String) -> RowPlan {
    RowPlan::Fault(RowFault {
        column: None,
        header: None,
        field: Some(field.into()),
        why,
    })
}

impl Cells<'_> {
    /// The group's own value of a field: only its first row carries them, whatever row that is now.
    pub(crate) fn of(&self, field: &str) -> Option<&str> {
        self.group
            .rows
            .iter()
            .find_map(|(_, values)| values.get(field))
            .map(String::as_str)
    }

    pub(crate) fn whole(&self, field: &str) -> Option<&str> {
        self.mapping.fixed.get(field).map(|value| value.trim())
    }

    pub(crate) fn need(&self, field: &'static str) -> Result<&str, Stop> {
        self.of(field)
            .ok_or_else(|| Stop::Fault(field, format!("{} has no {field}", self.group.name)))
    }

    pub(crate) fn amount(&self, field: &'static str) -> Result<i64, Stop> {
        let text = self.need(field)?;
        cents(text).ok_or_else(|| {
            let how = if text.contains(',') {
                ": write it without a comma"
            } else {
                ""
            };
            Stop::Fault(field, format!("{text} is not an amount in cents{how}"))
        })
    }

    /// An amount of the order that may be left empty: nothing.
    pub(crate) fn amount_or_none(&self, field: &'static str) -> Result<i64, Stop> {
        self.of(field).map_or(Ok(0), |_| self.amount(field))
    }

    pub(crate) fn moment(&self, field: &'static str) -> Result<Option<String>, Stop> {
        self.of(field)
            .map(|text| {
                time(text).ok_or_else(|| {
                    Stop::Fault(field, format!("\"{text}\" is not a time with its offset, such as 2026-12-22 14:03:11 +0800"))
                })
            })
            .transpose()
    }

    /// The one value every row of the group has for a field; a fault when two rows say two things.
    pub(crate) fn same(&self, field: &'static str) -> Result<Option<&str>, Stop> {
        let mut found: Option<(i64, &str)> = None;
        for (row, values) in &self.group.rows {
            let Some(value) = values.get(field) else {
                continue;
            };
            match found {
                Some((first, known)) if !known.eq_ignore_ascii_case(value) => {
                    return Err(Stop::Fault(
                        field,
                        format!("row {first} says {known} and row {row} says {value}"),
                    ));
                }
                Some(_) => {}
                None => found = Some((*row, value)),
            }
        }
        Ok(found.map(|(_, value)| value))
    }

    pub(crate) fn same_day(&self, field: &'static str) -> Result<String, Stop> {
        let text = self
            .same(field)?
            .ok_or_else(|| Stop::Fault(field, format!("{} has no {field}", self.group.name)))?;
        day(text).ok_or_else(|| {
            Stop::Fault(
                field,
                format!("\"{text}\" is not a day, such as 2026-12-22"),
            )
        })
    }

    /// A cell of one row that must be there.
    pub(crate) fn cell(&self, at: usize, field: &'static str) -> Result<&str, Stop> {
        let (row, values) = &self.group.rows[at];
        values.get(field).map(String::as_str).ok_or_else(|| {
            Stop::Fault(field, format!("row {row}: required, and the cell is empty"))
        })
    }

    pub(crate) fn cell_cents(&self, at: usize, field: &'static str) -> Result<i64, Stop> {
        let text = self.cell(at, field)?;
        cents(text).ok_or_else(|| {
            Stop::Fault(
                field,
                format!(
                    "row {}: {text} is not an amount in cents",
                    self.group.rows[at].0
                ),
            )
        })
    }
}
