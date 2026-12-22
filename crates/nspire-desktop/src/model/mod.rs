//! The app's logic without widgets, unit-tested on its own: formats, rows and sorting, names, transfer plans
//! and drop decisions, error messages, writes to files, screen capture naming, the OS update checks, document editing, the
//! Calculator menu, the Catalog, the Finance Solver, the Notes math boxes and chem boxes, the Python menus and
//! the keypad, the Utilities Symbols grid, the Calculator's statistics dialogs, the Graphs menu, what to install
//! when a part is missing, the colours of a Lua script.

pub mod calcmenu;
pub mod capture;
pub mod catalog;
pub mod conic;
pub mod datastats;
pub mod datastatsmenu;
pub mod diffeq;
pub mod doc;
pub mod errors;
pub mod files;
pub mod finance;
pub mod format;
pub mod func;
pub mod geometrymenu;
pub mod graphsmenu;
pub mod handhelds;
pub mod imagefile;
pub mod keypad;
pub mod listing;
pub mod lists;
pub mod luasyntax;
pub mod mathbox;
pub mod mathwiz;
pub mod names;
pub mod osupdate;
pub mod progmenu;
pub mod pychoices;
pub mod pymenu;
pub mod sequence;
pub mod setup;
pub mod sheetclip;
pub mod slider;
pub mod symbols;
pub mod template;
pub mod testcurve;
pub mod threedmenu;
pub mod transfer;
pub mod wizards;
