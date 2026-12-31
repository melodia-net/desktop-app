use crate::Length;

/// A score with its page setup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// Paper size and margins.
    pub page: PageSetup,
    /// The staves, from top to bottom.
    pub staves: Vec<Staff>,
}

impl Default for Document {
    /// One staff on an A4 page.
    fn default() -> Self {
        Self {
            page: PageSetup::default(),
            staves: vec![Staff { top: Length::ZERO }],
        }
    }
}

/// Paper size and margins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageSetup {
    /// Width of the paper.
    pub width: Length,
    /// Height of the paper.
    pub height: Length,
    /// Space kept free on all four sides.
    pub margin: Length,
}

impl Default for PageSetup {
    /// A4 portrait with 15 mm margins.
    fn default() -> Self {
        Self {
            width: Length::from_mm(210),
            height: Length::from_mm(297),
            margin: Length::from_mm(15),
        }
    }
}

/// One staff of the score.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staff {
    /// Distance from the top of the system to the staff's top line.
    pub top: Length,
}
