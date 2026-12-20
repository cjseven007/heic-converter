use serde::Deserialize;

// These mirror src/lib/types.ts. serde's camelCase renaming makes
// "targetSize", "stripGps" etc. map onto these enums automatically.

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OutputFormat {
    Jpeg,
    Png,
    Webp,
}

impl OutputFormat {
    pub fn extension(self) -> &'static str {
        match self {
            OutputFormat::Jpeg => "jpg",
            OutputFormat::Png => "png",
            OutputFormat::Webp => "webp",
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SizeMode {
    Quality,
    TargetSize,
    MaxDimension,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MetadataMode {
    KeepAll,
    KeepBasic,
    StripGps,
    StripAll,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ConvertOptions {
    pub format: OutputFormat,
    pub size_mode: SizeMode,
    pub quality: u8,
    pub target_size_kb: u32,
    pub max_dimension: u32,
    pub metadata: MetadataMode,
    pub to_srgb: bool,
    pub output_dir: Option<String>,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            format: OutputFormat::Jpeg,
            size_mode: SizeMode::Quality,
            quality: 85,
            target_size_kb: 1024,
            max_dimension: 2048,
            metadata: MetadataMode::StripGps,
            to_srgb: true,
            output_dir: None,
        }
    }
}
