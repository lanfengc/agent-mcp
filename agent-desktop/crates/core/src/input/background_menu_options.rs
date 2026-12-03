use crate::Point;

#[derive(Debug, Clone)]
pub struct BackgroundMenuOptions {
    pub anchor: Point,
    pub item: Point,
    pub away: Point,
    pub template_png: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct BackgroundMenuLinkOptions {
    pub anchor: Point,
    pub item: Point,
    pub away: Point,
    pub link_name: String,
}
