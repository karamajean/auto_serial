//! Frontend-independent logic shared by the CLI and the GUI:
//! device scanning, line splitting, log file naming and log highlighting.
//! Must not depend on any terminal or GUI crate.

pub mod backspace;
pub mod highlight;
pub mod linesplit;
pub mod logfile;
pub mod scan;
pub mod timestamp;
