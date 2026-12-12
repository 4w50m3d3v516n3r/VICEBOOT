// An application: a list of notes, kept on the disk.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

const FILE: &str = "notes";
const MOST: usize = 15; // notes: one row of the screen each
const LENGTH: usize = 34; // characters in a note

/// All notes in one piece of text, as they are in the file: each ends with `\n`.
struct Notes {
    text: [u8; MOST * (LENGTH + 1)],
    end: usize, // how much of it is used
}

impl Notes {
    /// The notes one after the other, with the `\n`.
    fn lines(&self) -> impl Iterator<Item = &[u8]> {
        self.text[..self.end].split_inclusive(|c| *c == b'\n')
    }

    fn count(&self) -> usize {
        self.lines().count()
    }

    fn add(&mut self, note: &str) {
        for c in note.bytes().chain([b'\n']) {
            self.text[self.end] = c;
            self.end += 1;
        }
    }

    /// Takes note `n` out (they count from 0). What is behind it moves up.
    fn remove(&mut self, n: usize) {
        let from: usize = self.lines().take(n).map(|l| l.len()).sum();
        let length = self.lines().nth(n).map_or(0, |l| l.len());
        self.text.copy_within(from + length..self.end, from);
        self.end -= length;
    }
}

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::Blue);
    screen::clear();
    println!("Reading the disk ...");

    let mut notes = Notes { text: [0; MOST * (LENGTH + 1)], end: 0 };
    let mut message = match file::load(FILE, &mut notes.text) {
        Ok(length) => {
            notes.end = length;
            "Welcome back!"
        }
        Err(file::Error::NotFound) => "A new list. Press A to add a note.",
        Err(_) => "No disk to read. Is one in the drive?",
    };

    let mut saved = true;
    loop {
        show(&notes, message);
        message = "";
        match keyboard::wait_key() {
            Key::Char('a') if notes.count() == MOST => message = "The list is full.",
            Key::Char('a') => {
                let mut buffer = [0; LENGTH];
                let note = ask("New note:", &mut buffer);
                if !note.is_empty() {
                    notes.add(note);
                    saved = false;
                }
            }
            Key::Char('d') => {
                let mut buffer = [0; 2];
                match ask("Delete which number?", &mut buffer).parse::<u8>() {
                    Ok(n) if n >= 1 && n as usize <= notes.count() => {
                        notes.remove(n as usize - 1);
                        saved = false;
                    }
                    _ => message = "There is no such note.",
                }
            }
            Key::Char('s') => {
                bottom("Saving ...");
                // replace: save, also if the file is there already.
                match file::replace(FILE, &notes.text[..notes.end]) {
                    Ok(()) => {
                        saved = true;
                        message = "Saved.";
                    }
                    Err(e) => {
                        // The error knows what is wrong and what helps.
                        bottom("");
                        println!("{e}");
                        print!("Press a key.");
                        keyboard::wait_key();
                    }
                }
            }
            Key::Char('q') if saved => return,
            Key::Char('q') => {
                if ask("Quit without saving? (y/n)", &mut [0]) == "y" {
                    return;
                }
            }
            _ => {}
        }
    }
}

/// The whole screen: title, list, menu, message.
fn show(notes: &Notes, message: &str) {
    screen::set_text_color(Color::Yellow);
    screen::clear();
    println!("My notes\n");
    screen::set_text_color(Color::White);
    for (n, line) in notes.lines().enumerate() {
        print!("{}. ", n as u8 + 1);
        screen::print(core::str::from_utf8(line).unwrap_or("?\n"));
    }
    screen::set_text_color(Color::LightBlue);
    screen::move_to(0, 19);
    print!("A add   D delete   S save   Q quit");
    screen::set_text_color(Color::LightGreen);
    bottom(message);
}

/// Writes into the empty rows at the bottom.
fn bottom(text: &str) {
    screen::move_to(0, 21);
    for _ in 0..3 {
        print!("                                       \n");
    }
    screen::move_to(0, 21);
    screen::print(text);
}

/// Asks a question at the bottom and gives what was typed.
fn ask<'a>(question: &str, buffer: &'a mut [u8]) -> &'a str {
    bottom(question);
    screen::move_to(0, 22);
    screen::read_line(buffer)
}
