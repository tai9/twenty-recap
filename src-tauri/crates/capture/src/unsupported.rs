use crate::{Display, Event, Kind, Options, Permission};
use anyhow::{Result, bail};
use recap_lang::tr;

fn message() -> &'static str { tr!("Screen recording is not supported on this operating system yet.", "Hệ điều hành này chưa được hỗ trợ ghi màn hình.") }

pub fn permission(_: Kind) -> Permission { Permission::Denied }
pub fn request_permission(_: Kind) -> Permission { Permission::Denied }
pub fn displays() -> Result<Vec<Display>> { bail!(message()) }

pub struct Recorder;
impl Recorder {
    pub fn start(_: Options, _: Box<dyn Fn(Event) + Send + Sync>) -> Result<Recorder> { bail!(message()) }
    pub fn stop(self) -> Result<f64> { bail!(message()) }
}

pub mod media {
    use super::*;
    use crate::media::Info;
    use std::path::Path;

    fn message() -> &'static str { tr!("This operating system is not supported yet.", "Hệ điều hành này chưa được hỗ trợ.") }

    pub fn info(_: &Path) -> Result<Info> { bail!(message()) }
    pub fn screenshots(_: &Path, _: &Path, _: &mut dyn FnMut(f64) -> bool) -> Result<()> { bail!(message()) }
    pub fn convert(_: &Path, _: &Path, _: &mut dyn FnMut(f64) -> bool) -> Result<()> { bail!(message()) }

    pub struct Sound;
    impl Sound {
        pub fn open(_: &Path, _: Option<&Path>) -> Result<Sound> { bail!(message()) }
        pub fn next(&mut self) -> Result<Option<Vec<f32>>> { bail!(message()) }
        pub fn finish(&mut self) -> Result<()> { bail!(message()) }
    }
}
