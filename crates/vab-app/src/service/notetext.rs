#![allow(unused_imports)]

use crate::AppError;
use crate::notetext::*;
use std::future::Future;
use vab_domain::permission::{Action, Actor, Function};

#[macro_export]
macro_rules! notetext_ops {
    ($m:ident) => {
        $m! {
            NotetextPort, NotetextService;
            list_note_texts(year: i32) -> Vec<NoteTextRow> = FinancialStatements.USE;
            save_note_text(year: i32, section: &str, body: &str) -> Option<NoteTextRow> = FinancialStatements.CREATE;
            note_facts() -> NoteFacts = FinancialStatements.USE;
            copy_note_texts(from_year: i32, year: i32, overwrite: bool) -> usize = FinancialStatements.CREATE;
            list_interim_note_texts(to: &str) -> Vec<NoteTextRow> = FinancialStatements.USE;
            save_interim_note_text(to: &str, section: &str, body: &str) -> Option<NoteTextRow> = FinancialStatements.CREATE;
            copy_interim_note_texts(from_to: &str, to: &str, overwrite: bool) -> usize = FinancialStatements.CREATE;
        }
    };
}

notetext_ops!(define_service);
