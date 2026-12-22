//! A small VT100 for tests: it plays the output of a full-screen program
//! into a grid of characters, so that a test compares screens instead of
//! escape sequences (ADR-0048).
//!
//! It knows what the TUI library sends: CUP, the moves A to D, ED, EL, SGR
//! (whose styles it drops), the alternate screen (`?1049`) and the cursor's
//! visibility (`?25`). A new line also returns the carriage, as the host's
//! terminal does for Triune OS.

/// A terminal of `rows` by `columns`.
pub struct Screen {
    rows: usize,
    columns: usize,
    main: Vec<Vec<char>>,
    alternate: Option<Vec<Vec<char>>>,
    row: usize,
    column: usize,
    saved: (usize, usize),
    /// The alternate screen as it was each time a program left it.
    pub left: Vec<String>,
}

impl Screen {
    pub fn new(rows: usize, columns: usize) -> Self {
        Self {
            rows,
            columns,
            main: vec![vec![' '; columns]; rows],
            alternate: None,
            row: 0,
            column: 0,
            saved: (0, 0),
            left: Vec::new(),
        }
    }

    /// The screen shown now, a line per row, without trailing blanks, and
    /// without the blank rows at the bottom.
    pub fn text(&self) -> String {
        Self::show(self.grid())
    }

    fn show(grid: &[Vec<char>]) -> String {
        let lines: Vec<String> = grid
            .iter()
            .map(|r| {
                r.iter()
                    .filter(|&&c| c != '\0')
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect();
        let used = lines
            .iter()
            .rposition(|l| !l.is_empty())
            .map_or(0, |i| i + 1);
        lines[..used].join("\n")
    }

    fn grid(&self) -> &Vec<Vec<char>> {
        self.alternate.as_ref().unwrap_or(&self.main)
    }

    fn grid_mut(&mut self) -> &mut Vec<Vec<char>> {
        self.alternate.as_mut().unwrap_or(&mut self.main)
    }

    fn new_line(&mut self) {
        self.column = 0;
        if self.row + 1 < self.rows {
            self.row += 1;
        } else {
            let columns = self.columns;
            let grid = self.grid_mut();
            grid.remove(0);
            grid.push(vec![' '; columns]);
        }
    }

    fn put(&mut self, c: char) {
        if self.column >= self.columns {
            self.new_line();
        }
        let (row, column) = (self.row, self.column);
        self.grid_mut()[row][column] = c;
        self.column += 1;
        // Of East Asia, two cells: the other one shows nothing.
        if ('\u{2e80}'..'\u{ff61}').contains(&c) && column + 1 < self.columns {
            self.grid_mut()[row][column + 1] = '\0';
            self.column += 1;
        }
    }

    /// Plays `output` into the screen.
    pub fn play(&mut self, output: &str) {
        let mut chars = output.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\n' => self.new_line(),
                '\r' => self.column = 0,
                '\x08' => self.column = self.column.saturating_sub(1),
                '\x1b' => {
                    if chars.next_if_eq(&'[').is_none() {
                        continue;
                    }
                    let private = chars.next_if_eq(&'?').is_some();
                    let mut params = String::new();
                    while let Some(&p) = chars.peek() {
                        if p.is_ascii_digit() || p == ';' {
                            params.push(p);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                    let Some(f) = chars.next() else { break };
                    self.escape(private, &params, f);
                }
                c if c >= ' ' => self.put(c),
                _ => {}
            }
        }
    }

    fn escape(&mut self, private: bool, params: &str, f: char) {
        let n: Vec<usize> = params.split(';').map(|p| p.parse().unwrap_or(0)).collect();
        let first = n.first().copied().unwrap_or(0);
        let count = first.max(1);
        match (private, f) {
            (true, 'h') if first == 1049 => {
                self.saved = (self.row, self.column);
                self.alternate = Some(vec![vec![' '; self.columns]; self.rows]);
            }
            (true, 'l') if first == 1049 => {
                if let Some(grid) = self.alternate.take() {
                    self.left.push(Self::show(&grid));
                }
                (self.row, self.column) = self.saved;
            }
            (false, 'H' | 'f') => {
                let column = n.get(1).copied().unwrap_or(1).max(1);
                self.row = (count - 1).min(self.rows - 1);
                self.column = (column - 1).min(self.columns - 1);
            }
            (false, 'A') => self.row = self.row.saturating_sub(count),
            (false, 'B') => self.row = (self.row + count).min(self.rows - 1),
            (false, 'C') => self.column = (self.column + count).min(self.columns - 1),
            (false, 'D') => self.column = self.column.saturating_sub(count),
            (false, 'J') => {
                let (row, column, columns) = (self.row, self.column, self.columns);
                let grid = self.grid_mut();
                match first {
                    0 => {
                        grid[row][column..].fill(' ');
                        for r in &mut grid[row + 1..] {
                            r.fill(' ');
                        }
                    }
                    _ => {
                        for r in grid.iter_mut() {
                            *r = vec![' '; columns];
                        }
                    }
                }
            }
            (false, 'K') => {
                let (row, column) = (self.row, self.column);
                let line = &mut self.grid_mut()[row];
                match first {
                    0 => line[column..].fill(' '),
                    1 => line[..=column].fill(' '),
                    _ => line.fill(' '),
                }
            }
            _ => {}
        }
    }
}
