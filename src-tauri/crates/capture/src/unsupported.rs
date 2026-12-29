use crate::{Display, Event, Kind, Options, Permission};
use anyhow::{Result, bail};

const MESSAGE: &str = "Hệ điều hành này chưa được hỗ trợ ghi màn hình.";

pub fn permission(_: Kind) -> Permission { Permission::Denied }
pub fn request_permission(_: Kind) -> Permission { Permission::Denied }
pub fn displays() -> Result<Vec<Display>> { bail!(MESSAGE) }

pub struct Recorder;
impl Recorder {
    pub fn start(_: Options, _: Box<dyn Fn(Event) + Send + Sync>) -> Result<Recorder> { bail!(MESSAGE) }
    pub fn stop(self) -> Result<f64> { bail!(MESSAGE) }
}
