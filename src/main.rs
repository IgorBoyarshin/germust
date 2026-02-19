mod db;

use std::cell::RefCell;
use std::cmp::PartialEq;
use std::error::Error;
use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter};
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use egui::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use rand::prelude::IteratorRandom;

#[derive(Deserialize)]
struct OldDbComplexConnectionsEntry {
    pub from: usize,
    pub to: Vec<usize>,
}

#[derive(Deserialize)]
struct OldDbComplexConnections {
    #[serde(rename(deserialize = "langFromTo"))]
    pub lang_from_to: Vec<Vec<Vec<OldDbComplexConnectionsEntry>>>,
}

#[derive(Deserialize)]
struct OldDbComplexWordEntry {
    pub id: usize,
    #[serde(rename(deserialize = "w"))]
    pub word: String,
    #[serde(rename(deserialize = "s"))]
    pub score: f32,
}

#[derive(Deserialize)]
struct OldDbComplexLanguage {
    pub words: Vec<OldDbComplexWordEntry>,
}

struct OldComplexDb {
    connections: OldDbComplexConnections,
    eng: OldDbComplexLanguage,
    ger: OldDbComplexLanguage,
}

impl DrainIntoWordEntries for OldComplexDb {
    fn drain_into_word_entries(mut self) -> impl Iterator<Item=WordEntry> {
        let ger_map = self.ger.words.into_iter().map(|entry|{ (entry.id, (entry.word, entry.score as u32)) }).collect::<HashMap<_, _>>();
        let eng_map = self.eng.words.into_iter().map(|entry|{ (entry.id, (entry.word, entry.score as u32)) }).collect::<HashMap<_, _>>();

        self.connections.lang_from_to.swap_remove(0).swap_remove(1)
        .into_iter()
            .filter_map(move |entry|{
                let (word, score) = ger_map.get(&entry.from).expect("'from' not present");
                let translations: Vec<_> = entry.to.iter().map(|eng_id| eng_map.get(&eng_id).expect("'to' not present").0.clone()).collect();
                if word.is_empty() || translations.is_empty() {
                    None
                } else {
                    Some(WordEntry{
                        original: capitalize(decode_umlauts(word.clone())),
                        translations,
                        score: *score,
                        examples: Vec::new(),
                    })
                }
            })
    }
}

fn load_old_complex_db(path_connections: &str, path_eng: &str, path_ger: &str) -> Result<OldComplexDb, Box<dyn Error>> {
    Ok(OldComplexDb{
        connections: serde_json::from_reader(BufReader::new(File::open(path_connections)?))?,
        eng: serde_json::from_reader(BufReader::new(File::open(path_eng)?))?,
        ger: serde_json::from_reader(BufReader::new(File::open(path_ger)?))?,
    })
}

// #[derive(Deserialize)]
// struct OldDbFcd {
//     pub y: i64,
//     pub m: i64,
//     pub d: i64,
// }

#[derive(Deserialize, Default)]
struct OldDb {
    #[serde(rename(deserialize = "inProgress"))]
    pub in_progress: Vec<OldDbInProgressEntry>,
    pub learned: Vec<OldDbLearnedEntry>,
}

#[derive(Deserialize)]
struct OldDbInProgressEntry {
    pub w: String,
    pub cc: i64,
    // pub fcd: OldDbFcd,
    pub tr: Vec<String>,
    // #[serde(skip)]
    pub s: String,
    // #[serde(skip)]
    // pub t: String,
}

#[derive(Deserialize)]
struct OldDbLearnedEntry {
    pub w: String,
    pub tr: Vec<String>,
    // #[serde(skip)]
    pub s: String,
    // #[serde(skip)]
    // pub t: String,
}

#[derive(Serialize, Deserialize)]
#[derive(Clone)]
struct Date {
    year: u32,
    month: u32,
    day: u32
}

#[derive(Serialize, Deserialize)]
#[derive(Clone, PartialEq)]
struct WordEntry {
    #[serde(rename = "o")]
    original: String,
    #[serde(rename = "tr")]
    translations: Vec<String>,
    #[serde(rename = "s")]
    score: u32,
    #[serde(rename = "e")]
    examples: Vec<String>,
}

impl WordEntry {
    // fn get_flat_translations(&self) -> String {
    //     self.translations.join(", ")
    // }

    fn evaluate(&self, from_original: bool, attempt: &str) -> Evaluation {
        if !from_original {
            panic!("not implemented reverse evaluation");
        }

        let answers = attempt.split_terminator(',').map(|s| s.trim()).collect::<HashSet<_>>();

        fn similar(str1: &str, str2: &str) -> Evaluation {
            match levenshtein::levenshtein(str1, str2) {
                0 => Evaluation::Correct,
                1..2 => Evaluation::Partial,
                _ => Evaluation::Wrong,
            }
        }

        let (correct, partial, wrong) = answers.into_iter().map(|answer|
            self.translations.iter()
                .map(|translation| similar(answer, translation))
                .max().expect("empty translations"))
            .fold((0, 0, 0), |(c, p, w), curr| {
                match curr {
                    Evaluation::Correct => (c+1, p, w),
                    Evaluation::Partial => (c, p+1, w),
                    Evaluation::Wrong => (c, p, w+1),
                }
            });

        println!("{} {} {}", correct, partial, wrong);
        if partial == 0 && wrong == 0 {
            return Evaluation::Correct;
        }
        if correct > 0 || partial > 0 {
            return Evaluation::Partial;
        }
        Evaluation::Wrong
    }
}

#[derive(PartialEq, Eq, Clone, Copy, Ord, PartialOrd)]
enum Evaluation {
    Wrong,
    Partial,
    Correct,
}

// impl Into<usize> for Evaluation {
//     fn into(self) -> usize {
//         match self {
//             Evaluation::Correct => 2,
//             Evaluation::Partial => 1,
//             Evaluation::Wrong => 0,
//         }
//     }
// }

impl Evaluation {
    // fn to_praise(&self) -> &str {
    //     match self {
    //         Evaluation::Correct => "Correct",
    //         Evaluation::Partial => "Good",
    //         Evaluation::Wrong => "Bad",
    //     }
    // }

    fn delta(self) -> i32 {
        match self {
            Evaluation::Correct => 1,
            Evaluation::Partial => 1,
            Evaluation::Wrong  => -1,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct NewDb {
    german_to_english: Vec<WordEntry>,
}

impl NewDb {
    fn new(word_entries: Vec<WordEntry>) -> NewDb {
        NewDb {
            german_to_english: word_entries,
        }
    }
}

trait DrainIntoWordEntries {
    fn drain_into_word_entries(self) -> impl Iterator<Item=WordEntry>;
}

impl DrainIntoWordEntries for OldDb {
    fn drain_into_word_entries(self) -> impl Iterator<Item=WordEntry> {
        self.in_progress.into_iter().map(|e| e.into())
            .chain(self.learned.into_iter().map(|e| e.into()))
    }
}

impl Into<WordEntry> for OldDbInProgressEntry {
    fn into(self) -> WordEntry {
        WordEntry {
            original: capitalize(decode_umlauts(self.w)),
            translations: self.tr,
            score: self.cc as u32,
            examples: if self.s.is_empty() {Vec::new()} else {vec![self.s]},
        }
    }
}

impl Into<WordEntry> for OldDbLearnedEntry {
    fn into(self) -> WordEntry {
        let learned_score = 5;

        WordEntry {
            original: capitalize(decode_umlauts(self.w)),
            translations: self.tr,
            score: learned_score,
            examples: if self.s.is_empty() {Vec::new()} else {vec![self.s]},
        }
    }
}

fn capitalize(s: String) -> String {
    if s.starts_with("das ") || s.starts_with("der ") || s.starts_with("die ") {
        let mut c = s.chars();
        if let Some(f) = c.nth(4) {
            return (&s[0..4]).to_string() + &f.to_uppercase().collect::<String>() + c.as_str();
        }
    }
    s
}

fn decode_umlauts(s: String) -> String {
    s.replace(";u", "ü").replace(";a", "ä").replace(";o", "ö").replace(";s", "ß")
}

// fn encode_umlauts(s: String) -> String {
//     s.replace("ü", ";u").replace("ä", ";a").replace("ö", ";o").replace("ß", ";s")
// }

fn load_old_db(path: &str) -> Result<OldDb, Box<dyn Error>> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);
    let old_db = serde_json::from_reader(reader)?;
    Ok(old_db)
}

struct UniqueWordEntriesVec(Vec<WordEntry>);

impl Into<Vec<WordEntry>> for UniqueWordEntriesVec {
    fn into(self) -> Vec<WordEntry> {
        self.0
    }
}

impl FromIterator<WordEntry> for UniqueWordEntriesVec {
    fn from_iter<I: IntoIterator<Item=WordEntry>>(iter: I) -> Self {
        let mut essence_to_score: HashMap<String, (Vec<String>, u32, Vec<String>)> = HashMap::new();
        for word_entry in iter {
            let key = word_entry.original;
            if let Some((translations, score, examples)) = essence_to_score.get_mut(&key) {
                let other_score = word_entry.score;
                let other_translations = word_entry.translations;
                let other_examples = word_entry.examples;
                if other_translations.len() > translations.len() {
                    *translations = other_translations;
                }
                *score = (other_score + score.clone()) / 2;
                *examples = examples.drain(..).chain(other_examples.into_iter()).collect();
            } else {
                essence_to_score.insert(key, (word_entry.translations, word_entry.score, word_entry.examples));
            }
        }
        UniqueWordEntriesVec(essence_to_score.into_iter()
            .map(|(original, (translations, score, examples))| WordEntry{original, translations, score, examples})
            .collect::<Vec<_>>())
    }
}


fn main() -> eframe::Result {
    eframe::run_native(
        "Germust",
        eframe::NativeOptions::default(),
        Box::new(|cc| Ok(Box::new(Germust::new(cc)))),
    )
}

struct WorkoutStyleAll {}

struct WorkoutStyleBatch {
    indices: Vec<usize>,
}

impl WorkoutStyleBatch {
    fn new(db: &NewDb, count: usize) -> WorkoutStyleBatch {
        let size = db.german_to_english.len();
        let indices = (0..size).choose_multiple(&mut rand::thread_rng(), count);
        WorkoutStyleBatch {
            indices,
        }
    }
}

trait GenerateIndex {
    fn generate(&self, db: &NewDb) -> Option<usize>;
    fn generate_omitting(&self, db: &NewDb, omit: usize) -> Option<usize> {
        loop {
            let result = self.generate(db);
            match result {
                None => return result,
                Some(index) => if index != omit {
                    return result
                }
            }
        }
    }
    fn get_style(&self) -> WorkoutStyle;
}

impl GenerateIndex for WorkoutStyleAll {
    fn generate(&self, db: &NewDb) -> Option<usize> {
        let size = db.german_to_english.len();
        if size == 0 {
            return None;
        }
        let index = rand::thread_rng().gen_range(0..size);
        Some(index)
    }

    fn get_style(&self) -> WorkoutStyle {
        WorkoutStyle::All
    }
}

impl GenerateIndex for WorkoutStyleBatch {
    fn generate(&self, db: &NewDb) -> Option<usize> {
        let size = self.indices.len();
        if size == 0 {
            return None;
        }

        let total_p = (1..=size).sum();
        let mut p = rand::thread_rng().gen_range(1..=total_p) as i32;
        let mut index = 0;
        loop {
            let weight = size - index;
            p -= weight as i32;
            if p <= 0 {
                break;
            }
            index += 1;
        }
        assert!(index < size);

        let mut indices = self.indices.clone();
        indices.sort_unstable_by_key(|&i| db.german_to_english[i].score);

        Some(indices[index])
    }

    fn get_style(&self) -> WorkoutStyle {
        WorkoutStyle::Batch
    }
}


#[derive(PartialEq)]
enum WorkoutStyle {
    All, Batch,
}

struct ModeWorkout {
    curr_user_input: String,
    state: WorkoutState,
    curr_index: Option<usize>,
    index_generator: Rc<RefCell<Box<dyn GenerateIndex>>>,
    curr_style: WorkoutStyle,
}

impl ModeWorkout {
    fn new(db: &NewDb, index_generator: Rc<RefCell<Box<dyn GenerateIndex>>>) -> ModeWorkout {
        let curr_style = index_generator.borrow().get_style();
        let curr_index = index_generator.borrow().generate(db);
        ModeWorkout {
            curr_user_input: "".to_owned(),
            state: WorkoutState::Answering(),
            curr_index,
            index_generator,
            curr_style,
        }
    }
}

#[derive(Default)]
struct EditMenu {
    original: String,
    translation: String,
    example: String,
    editing_index: Option<usize>,
}

// impl EditMenu {
//     fn clear(&mut self) {
//         self.original.clear();
//         self.translation.clear();
//         self.example.clear();
//         self.edi.clear();
//     }
// }

struct ModeDatabase {
    sort_by: SortBy,
    shown_indices: Vec<usize>,
    sorted_by_score_indices: Vec<usize>,
    edit_menu: EditMenu,
    index_generator: Rc<RefCell<Box<dyn GenerateIndex>>>,

    search_filter: String,
    performed_search_for_filter: String,
}

impl ModeDatabase {
    fn new(db: &NewDb, index_generator: Rc<RefCell<Box<dyn GenerateIndex>>>) -> ModeDatabase {
        let sorted_by_score_indices = ModeDatabase::generate_sorted_by_score_indices(&db.german_to_english);
        ModeDatabase {
            sort_by: SortBy::Index,
            shown_indices: (0..db.german_to_english.len()).collect(),
            sorted_by_score_indices,
            edit_menu: EditMenu::default(),
            search_filter: "".to_owned(),
            performed_search_for_filter: "".to_owned(),
            index_generator,
        }
    }

    fn generate_sorted_by_score_indices(word_entries: &Vec<WordEntry>) -> Vec<usize> {
        let mut sorted_by_score_indices = word_entries.iter().enumerate().collect::<Vec<_>>();
        sorted_by_score_indices.sort_unstable_by_key(|(_index, entry)| std::cmp::Reverse(entry.score));
        sorted_by_score_indices.into_iter().map(|(index, _entry)| index).collect()
    }
}

#[derive(PartialEq)]
enum SortBy {
    Index, Score,
}

enum WorkoutState {
    Answering(),
    Answered(Evaluation, String)
}

struct SharedData {
    db: NewDb,
}

trait Show {
    fn show(&mut self, ui: &mut Ui, shared_data: &mut SharedData);
}

impl Show for ModeDatabase {
    fn show(&mut self, ui: &mut Ui, shared_data: &mut SharedData) {
        // ==== Search ====
        ui.horizontal(|ui| {
            ui.strong("Search: ");

            let _input_search = TextEdit::singleline(&mut self.search_filter)
                .hint_text("filter")
                .show(ui);

            if ui.button("Clear").clicked() {
                self.search_filter = "".to_string();
            }

            if self.search_filter != self.performed_search_for_filter {
                self.performed_search_for_filter = self.search_filter.clone();
                if self.performed_search_for_filter.is_empty() {
                    self.shown_indices = (0..shared_data.db.german_to_english.len()).collect();
                    self.sorted_by_score_indices = ModeDatabase::generate_sorted_by_score_indices(&shared_data.db.german_to_english)
                } else {
                    let p = &self.performed_search_for_filter.to_lowercase();
                    self.shown_indices = shared_data.db.german_to_english.iter().enumerate()
                        .filter_map(|(i, w)|
                            if w.original.to_lowercase().contains(p) ||
                                w.translations.iter().any(|t| t.to_lowercase().contains(p)) ||
                                w.examples.iter().any(|e| e.to_lowercase().contains(p)) {
                                Some(i)
                            } else {
                                None
                            }
                        ).collect();
                    let mut sorted_by_score_indices = self.shown_indices.clone();
                    sorted_by_score_indices.sort_unstable_by_key(|&i| std::cmp::Reverse(shared_data.db.german_to_english[i].score));
                    self.sorted_by_score_indices = sorted_by_score_indices;
                }
            }
        });
        ui.separator();

        // ==== EditMenu ====
        ui.horizontal(|ui| {
            if let Some(index) = self.edit_menu.editing_index { // Edit existing
                let will_delete = self.edit_menu.original.is_empty() && self.edit_menu.translation.is_empty() && self.edit_menu.example.is_empty();
                if ui.button(if will_delete {"Delete"} else {"Save"}).clicked() {
                    if will_delete {
                        println!("Deleting");
                        shared_data.db.german_to_english.remove(index);
                        self.shown_indices = (0..shared_data.db.german_to_english.len()).collect();
                        self.sorted_by_score_indices = ModeDatabase::generate_sorted_by_score_indices(&shared_data.db.german_to_english);
                        *RefCell::borrow_mut(&self.index_generator) = Box::new(WorkoutStyleBatch::new(&shared_data.db, BATCH_SIZE));
                    } else {
                        let existing_word = &mut shared_data.db.german_to_english[index];
                        existing_word.original = self.edit_menu.original.clone();
                        existing_word.translations = self.edit_menu.translation.split_terminator(",").map(|s| s.trim().to_owned()).collect();
                        existing_word.examples = self.edit_menu.example.split_terminator(";").map(|s| s.trim().to_owned()).collect();
                    }

                    self.edit_menu = EditMenu::default(); // clear
                }
                if ui.button("Discard").clicked() {
                    self.edit_menu = EditMenu::default(); // clear
                }
            } else { // Add new
                if ui.button("Add").clicked() {
                    let new_word = WordEntry {
                        original: self.edit_menu.original.clone(),
                        translations: self.edit_menu.translation.split_terminator(",").map(|s| s.trim().to_owned()).collect(),
                        examples: self.edit_menu.example.split_terminator(";").map(|s| s.trim().to_owned()).collect(),
                        score: 0,
                    };
                    if !new_word.original.is_empty() && !new_word.translations.is_empty() {
                        println!("Adding");
                        shared_data.db.german_to_english.insert(0, new_word); // append to front
                        self.shown_indices = (0..shared_data.db.german_to_english.len()).collect();
                        self.sorted_by_score_indices = ModeDatabase::generate_sorted_by_score_indices(&shared_data.db.german_to_english);
                        *RefCell::borrow_mut(&self.index_generator) = Box::new(WorkoutStyleBatch::new(&shared_data.db, BATCH_SIZE));
                    }

                    self.edit_menu = EditMenu::default(); // clear
                }
                if ui.button("Discard").clicked() {
                    self.edit_menu = EditMenu::default(); // clear
                }
            }

            let _input_original = TextEdit::singleline(&mut self.edit_menu.original)
                .desired_width(100.0)
                .hint_text("original")
                .show(ui);
            let _input_translation = TextEdit::singleline(&mut self.edit_menu.translation)
                .desired_width(200.0)
                .hint_text("trans1, trans2")
                .show(ui);
            let _input_examples = TextEdit::singleline(&mut self.edit_menu.example)
                // .desired_width(40.0)
                .hint_text("example1; example2")
                .show(ui);
        });
        ui.separator();

        // ==== The DB table ====
        use egui_extras::{Column, TableBuilder};
        let available_height = ui.available_height();
        let row_height = ui.text_style_height(&TextStyle::Body);
        // let num_rows = shared_data.db.german_to_english.len();
        let num_rows = self.shown_indices.len();
        let table = TableBuilder::new(ui)
            // .striped(self.striped)
            // .resizable(self.resizable)
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::auto()) // #
            .column(Column::auto()) // $
            .column(Column::auto()) // Edit
            .column(Column::auto().at_least(140f32)) // Original
            .column(Column::auto()) // Translations
            .column(Column::remainder()) // Examples
            .min_scrolled_height(10.0)
            .max_scroll_height(available_height);

        table
            .header(20.0, |mut header| {
                header.col(|ui| {
                    ui.radio_value(&mut self.sort_by, SortBy::Index, "#");
                });
                header.col(|ui| {
                    ui.radio_value(&mut self.sort_by, SortBy::Score, "$");
                });
                header.col(|ui| {
                    ui.strong("Edit");
                });
                header.col(|ui| {
                    ui.strong("Original");
                });
                header.col(|ui| {
                    ui.strong("Translations");
                });
                header.col(|ui| {
                    ui.strong("Examples");
                });
            })
            .body(|body| {
                body.rows(row_height, num_rows, |mut row| {
                    let row_index = row.index();
                    let index = match self.sort_by {
                        SortBy::Index => self.shown_indices[row_index],
                        SortBy::Score => self.sorted_by_score_indices[row_index],
                    };
                    let entry = &shared_data.db.german_to_english[index];

                    row.col(|ui| {
                        ui.label((num_rows - row_index).to_string());
                    });
                    row.col(|ui| {
                        ui.label(&entry.score.to_string());
                    });
                    row.col(|ui| {
                        if ui.button("Edit").clicked() {
                            self.edit_menu = EditMenu{
                                original: entry.original.clone(),
                                translation: entry.translations.join(", "),
                                example: entry.examples.join("; "),
                                editing_index: Some(index),
                            };
                        }
                    });
                    row.col(|ui| {
                        ui.label(&entry.original);
                    });
                    row.col(|ui| {
                        ui.label(&entry.translations.join(", "));
                    });
                    row.col(|ui| {
                        ui.label(&entry.examples.join("; "));
                    });
                });
            });
    }
}

impl Show for ModeWorkout {
    fn show(&mut self, ui: &mut Ui, shared_data: &mut SharedData) {
        ui.horizontal(|ui| {
            ui.strong("Mode: ");

            if ui.add_enabled(self.curr_style != WorkoutStyle::All, Button::new("All")).clicked() {
                println!("Switching to style All");
                *RefCell::borrow_mut(&self.index_generator) = Box::new(WorkoutStyleAll{});
                self.curr_style = self.index_generator.borrow().get_style();
                self.curr_index = self.index_generator.borrow().generate(&shared_data.db);

                self.state = WorkoutState::Answering();
                self.curr_user_input.clear();
            }

            let text = if self.curr_style == WorkoutStyle::Batch {"Next batch"} else {"Batch"};
            if ui.add_enabled(true, Button::new(text)).clicked() {
                println!("Switching to style Batch");
                *RefCell::borrow_mut(&self.index_generator) = Box::new(WorkoutStyleBatch::new(&shared_data.db, BATCH_SIZE));
                self.curr_style = self.index_generator.borrow().get_style();
                self.curr_index = self.index_generator.borrow().generate(&shared_data.db);

                self.state = WorkoutState::Answering();
                self.curr_user_input.clear();
            }
        });

        if self.curr_index.is_none() {
            ui.label("<no words in db>");
            return;
        }
        let word_index = self.curr_index.unwrap();
        let word_entry = &mut shared_data.db.german_to_english[word_index];

        let is_german = true;
        let lang_label = if is_german {"ger"} else {"eng"};
        ui.horizontal(|ui|{
            ui.label(format!("[{}] {} --", lang_label, &word_entry.original));

            let enabled = if let WorkoutState::Answering() = self.state {true} else {false};
            let user_input = TextEdit::singleline(&mut self.curr_user_input)
                .interactive(enabled)
                .hint_text("trans1, trans2")
                .show(ui);
            if enabled {
                user_input.response.request_focus();
            }
            // user_input_id = Some(user_input.response.id);
        });

        ui.separator();
        if !word_entry.examples.is_empty() {
            word_entry.examples.iter().for_each(|e|{
                ui.label(format!("- {};", e));
            });
            ui.separator();
        }

        match self.state {
            WorkoutState::Answering() => {},
            WorkoutState::Answered(ref evaluation, ref full_translation) => {
                let color = match evaluation {
                    Evaluation::Correct => Color32::from_rgb(0, 200, 0),
                    Evaluation::Partial => Color32::from_rgb(200, 170, 0),
                    Evaluation::Wrong => Color32::from_rgb(255, 0, 0),
                };
                ui.colored_label(color, format!("[{}] {} -- {} [{}]", lang_label, &word_entry.original, full_translation, word_entry.score));
            },
        }

        // Logic
        match self.state {
            WorkoutState::Answering() => {
                let transition = self.curr_user_input.len() > 0 && ui.input(|i| i.key_pressed(Key::Enter));
                if transition {
                    let evaluation = word_entry.evaluate(true, &self.curr_user_input);
                    let new_score = word_entry.score as i32 + evaluation.delta();
                    let new_score = if new_score > 0 {new_score as u32} else {0};

                    word_entry.score = new_score;
                    self.state = WorkoutState::Answered(evaluation, word_entry.translations.join(", "));
                }
            },
            WorkoutState::Answered(_,_) => {
                let transition = ui.input(|i| i.key_pressed(Key::Enter));
                if transition {
                    self.curr_user_input.clear();
                    self.state = WorkoutState::Answering();
                    self.curr_index = self.index_generator.borrow().generate_omitting(&shared_data.db, word_index);
                    // if let Some(id) = user_input_id {
                    //     ui.memory_mut(|m| m.request_focus(id));
                    // }
                }
            },
        }
    }
}

struct Germust {
    curr_mode: Box<dyn Show>,
    shared_data: SharedData,
    failed_to_load: bool,
    workout_index_generator: Rc<RefCell<Box<dyn GenerateIndex>>>,
}

const NEW_DB_PATH: &str = "./db/new.json";
const NEW_DB_FAILED_PATH: &str = "./db/new_failed.json";
const BATCH_SIZE: usize = 20;

impl Germust {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        // Customize egui here with cc. egui_ctx. set_fonts and cc. egui_ctx. set_visuals.
        // Restore app state using cc. storage (requires the "persistence" feature).
        // Use the cc. gl (a glow::Context) to create graphics shaders and buffers that you can use
        // for e.g. egui::PaintCallback.

        let from_new_db = true;
        let mut failed_to_load = false;
        let new_db = if from_new_db {
            Germust::load_from_file(NEW_DB_PATH).unwrap_or_else(|e| {
                println!("Failed to load DB: {}", e);
                failed_to_load = true;
                NewDb::new(vec![])
            })
        } else {
            let old_db_iter = load_old_db("./db/old/words.json")
                .unwrap()
                .drain_into_word_entries();
            let old_complex_db_iter = load_old_complex_db(
                "./db/old/connections_n.json",
                "./db/old/eng_n.json",
                "./db/old/ger_n.json")
                .unwrap()
                .drain_into_word_entries();

            let word_entries = old_db_iter.chain(old_complex_db_iter).collect::<UniqueWordEntriesVec>().into();
            NewDb::new(word_entries)
        };

        let boxed: Box<dyn GenerateIndex> = Box::new(WorkoutStyleBatch::new(&new_db, BATCH_SIZE));
        let workout_index_generator = Rc::new(RefCell::new(boxed));
        let curr_mode = Box::new(ModeWorkout::new(&new_db, workout_index_generator.clone()));
        Germust{
            shared_data: SharedData{
                db: new_db,
            },
            curr_mode,
            failed_to_load,
            workout_index_generator,
        }
    }

    fn save_to_file(new_db: &NewDb, path: &str) -> Result<(), Box<dyn Error>> {
        Ok(serde_json::to_writer(BufWriter::new(OpenOptions::new().write(true).create(true).open(path)?), &new_db)?)
    }

    fn load_from_file(path: &str) -> Result<NewDb, Box<dyn Error>> {
        Ok(serde_json::from_reader(BufReader::new(File::open(path)?))?)
    }
}

impl Drop for Germust {
    fn drop(&mut self) {
        let db = &self.shared_data.db;
        let path = if self.failed_to_load {NEW_DB_FAILED_PATH} else {NEW_DB_PATH};
        if let Err(e) = Germust::save_to_file(db, path) {
            println!("Failed to dump: {}", e);
        }
    }
}

impl eframe::App for Germust {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        CentralPanel::default().show(ctx, |ui| {
            ui.heading("Germust");

            ui.separator();
            ui.horizontal(|ui|{
                if ui.button("Workout!").clicked() {
                    self.curr_mode = Box::new(ModeWorkout::new(&self.shared_data.db, self.workout_index_generator.clone()));
                } else if ui.button("Database").clicked() {
                    self.curr_mode = Box::new(ModeDatabase::new(&self.shared_data.db, self.workout_index_generator.clone()));
                }
            });
            ui.separator();

            self.curr_mode.show(ui, &mut self.shared_data);
        });
    }
}
