use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::ops::Range;
use std::sync::Arc;

use lewton::inside_ogg::OggStreamReader;
use melodia_play::Sound;

use crate::region::{self, Generators, Modulator, Region, Sample};

/// The keys that a score uses, one bit for each.
pub(crate) type Keys = u128;

/// Why a file of instrument sounds cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BankError {
    /// The file is not a SoundFont, or it is damaged.
    Invalid,
    /// The file has no instruments.
    Empty,
}

impl std::fmt::Display for BankError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "the SoundFont is damaged",
            Self::Empty => "the SoundFont has no instruments",
        })
    }
}

impl std::error::Error for BankError {}

/// A SoundFont file, in the SF2 format or the compressed SF3 format.
///
/// A full set of instruments takes hundreds of megabytes once unpacked, so only
/// the notes that a score uses are. They are then kept for the next score.
pub struct SoundBank {
    file: Cow<'static, [u8]>,
    samples: Range<usize>,
    presets: Vec<Preset>,
    preset_zones: Vec<Zone>,
    instruments: Vec<Range<usize>>,
    instrument_zones: Vec<Zone>,
    headers: Vec<SampleHeader>,
    unpacked: HashMap<usize, Arc<Sample>>,
}

struct Preset {
    bank: u16,
    program: u16,
    zones: Range<usize>,
}

/// Settings for a range of keys and velocities.
struct Zone {
    generators: Vec<(u16, i16)>,
    modulators: Vec<Modulator>,
}

impl Zone {
    fn get(&self, generator: usize) -> Option<i16> {
        self.generators
            .iter()
            .find(|(kind, _)| usize::from(*kind) == generator)
            .map(|(_, value)| *value)
    }

    fn target(&self, generator: usize) -> Option<usize> {
        self.get(generator)
            .map(|value| value.cast_unsigned().into())
    }

    fn range(&self, generator: usize) -> Option<(u8, u8)> {
        self.get(generator).map(|range| {
            let [low, high] = range.to_le_bytes();
            (low, high)
        })
    }
}

struct SampleHeader {
    start: usize,
    end: usize,
    loop_start: usize,
    loop_end: usize,
    rate: u32,
    key: u8,
    correction: i8,
    compressed: bool,
}

/// The sounds of one performance, ready to play.
#[derive(Default)]
pub(crate) struct Font {
    regions: HashMap<Sound, Vec<Region>>,
}

impl Font {
    pub(crate) fn regions(&self, sound: Sound) -> &[Region] {
        self.regions.get(&sound).map_or(&[], Vec::as_slice)
    }
}

impl SoundBank {
    /// Reads the list of instruments. The sounds themselves are unpacked later.
    ///
    /// # Errors
    ///
    /// Fails when the file is not a usable SoundFont.
    pub fn new(file: impl Into<Cow<'static, [u8]>>) -> Result<Self, BankError> {
        let file = file.into();
        let chunks = Chunks::read(&file).ok_or(BankError::Invalid)?;
        let mut bank = chunks.parse(&file).ok_or(BankError::Invalid)?;
        if bank.presets.is_empty() {
            return Err(BankError::Empty);
        }
        bank.file = file;
        Ok(bank)
    }

    /// Whether the file has this sound. Another one plays when it does not.
    #[must_use]
    pub fn has(&self, sound: Sound) -> bool {
        self.find(sound.bank.into(), sound.program.into()).is_some()
    }

    fn find(&self, bank: u16, program: u16) -> Option<&Preset> {
        self.presets
            .iter()
            .find(|preset| (preset.bank, preset.program) == (bank, program))
    }

    /// The preset for a sound, or the closest one that the file has.
    fn preset(&self, sound: Sound) -> &Preset {
        let (bank, program) = (sound.bank.into(), sound.program.into());
        let standard = if bank == 128 { (128, 0) } else { (0, program) };
        self.find(bank, program)
            .or_else(|| self.find(standard.0, standard.1))
            .or_else(|| self.find(0, 0))
            .unwrap_or(&self.presets[0])
    }

    /// Unpacks the given keys of the given sounds.
    pub(crate) fn unpack(&mut self, sounds: &BTreeMap<Sound, Keys>) -> Result<Font, BankError> {
        let mut outlines = Vec::new();
        for (&sound, &keys) in sounds {
            outlines.push((sound, self.outlines(self.preset(sound), keys)));
        }
        let mut samples: Vec<usize> = outlines
            .iter()
            .flat_map(|(_, outlines)| outlines.iter().map(|outline| outline.sample))
            .filter(|sample| !self.unpacked.contains_key(sample))
            .collect();
        samples.sort_unstable();
        samples.dedup();
        let unpacked = self.unpack_samples(&samples).ok_or(BankError::Invalid)?;
        self.unpacked.extend(unpacked);

        let regions = outlines.into_iter().map(|(sound, outlines)| {
            let regions = outlines.into_iter().map(|outline| Region {
                keys: outline.keys,
                velocities: outline.velocities,
                generators: outline.generators,
                modulators: outline.modulators,
                sample: self.unpacked[&outline.sample].clone(),
            });
            (sound, regions.collect())
        });
        Ok(Font {
            regions: regions.collect(),
        })
    }

    /// Everything of a preset that plays any of the `keys`.
    fn outlines(&self, preset: &Preset, keys: Keys) -> Vec<Outline> {
        let mut outlines = Vec::new();
        let zones = &self.preset_zones[preset.zones.clone()];
        for (global, zone, instrument) in layers(zones, region::INSTRUMENT) {
            let Some(instrument) = self.instruments.get(instrument) else {
                continue;
            };
            let zones = &self.instrument_zones[instrument.clone()];
            for (inner_global, inner, sample) in layers(zones, region::SAMPLE) {
                let range = |generator| {
                    let of = |zone: &Zone, global: Option<&Zone>| {
                        zone.range(generator)
                            .or_else(|| global?.range(generator))
                            .unwrap_or((0, 127))
                    };
                    let (outer, inner) = (of(zone, global), of(inner, inner_global));
                    (outer.0.max(inner.0), outer.1.min(inner.1).min(127))
                };
                let (low, high) = range(region::KEY_RANGE);
                let is_used = (low..=high).any(|key| keys & 1 << key != 0);
                if !is_used || sample >= self.headers.len() {
                    continue;
                }
                let mut generators = Generators::default();
                let mut modulators = Modulator::DEFAULTS.to_vec();
                for zone in inner_global.into_iter().chain([inner]) {
                    generators.set(&zone.generators);
                    Modulator::replace(&mut modulators, &zone.modulators);
                }
                // A preset changes the settings of its instruments instead of
                // replacing them.
                let mut extra = Generators::zero();
                let mut extra_modulators = Vec::new();
                for zone in global.into_iter().chain([zone]) {
                    extra.set(&zone.generators);
                    Modulator::replace(&mut extra_modulators, &zone.modulators);
                }
                generators.add(&extra);
                modulators.extend(extra_modulators);
                modulators.retain(Modulator::has_effect);
                outlines.push(Outline {
                    keys: (low, high),
                    velocities: range(region::VELOCITY_RANGE),
                    generators,
                    modulators,
                    sample,
                });
            }
        }
        outlines
    }

    fn unpack_samples(&self, samples: &[usize]) -> Option<Vec<(usize, Arc<Sample>)>> {
        let unpack = |sample: &usize| Some((*sample, Arc::new(self.unpack_sample(*sample)?)));
        let threads = if cfg!(target_arch = "wasm32") {
            1
        } else {
            std::thread::available_parallelism().map_or(1, usize::from)
        };
        if threads == 1 || samples.len() < 2 {
            return samples.iter().map(unpack).collect();
        }
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads)
                .map(|first| {
                    // Each takes every nth sample, because neighbours are about
                    // as long as each other.
                    let mine = samples.iter().skip(first).step_by(threads);
                    scope.spawn(move || mine.map(unpack).collect::<Option<Vec<_>>>())
                })
                .collect();
            let mut all = Vec::new();
            for worker in workers {
                all.extend(worker.join().ok()??);
            }
            Some(all)
        })
    }

    fn unpack_sample(&self, sample: usize) -> Option<Sample> {
        let header = &self.headers[sample];
        let file = &self.file[self.samples.clone()];
        let sound: Vec<i16> = if header.compressed {
            let data = file.get(header.start..header.end)?;
            let mut reader = OggStreamReader::new(Cursor::new(data)).ok()?;
            let mut sound = Vec::new();
            while let Some(packet) = reader.read_dec_packet_generic::<Vec<Vec<i16>>>().ok()? {
                sound.extend(packet.first()?);
            }
            sound
        } else {
            let data = file.get(header.start.checked_mul(2)?..header.end.checked_mul(2)?)?;
            let (pairs, _) = data.as_chunks();
            pairs.iter().map(|pair| i16::from_le_bytes(*pair)).collect()
        };
        Some(Sample {
            loop_start: header.loop_start,
            loop_end: header.loop_end,
            rate: header.rate,
            key: header.key,
            correction: header.correction,
            sound,
        })
    }
}

/// A [`Region`] before its sample is unpacked.
struct Outline {
    keys: (u8, u8),
    velocities: (u8, u8),
    generators: Generators,
    modulators: Vec<Modulator>,
    sample: usize,
}

/// The zones that point at something, with what they point at. A first zone
/// that points nowhere has settings for all the others.
fn layers(zones: &[Zone], target: usize) -> impl Iterator<Item = (Option<&Zone>, &Zone, usize)> {
    let global = zones.first().filter(|zone| zone.get(target).is_none());
    zones
        .iter()
        .filter_map(move |zone| Some((global, zone, zone.target(target)?)))
}

/// Where each part of a SoundFont file is.
struct Chunks {
    samples: Range<usize>,
    lists: HashMap<[u8; 4], Range<usize>>,
}

impl Chunks {
    fn read(file: &[u8]) -> Option<Self> {
        if file.get(..4)? != b"RIFF" || file.get(8..12)? != b"sfbk" {
            return None;
        }
        let mut samples = None;
        let mut lists = HashMap::new();
        for (name, list) in Self::children(file, 12..file.len())? {
            if &name != b"LIST" || list.len() < 4 {
                continue;
            }
            for (name, content) in Self::children(file, list.start + 4..list.end)? {
                if &name == b"smpl" {
                    samples = Some(content);
                } else {
                    lists.insert(name, content);
                }
            }
        }
        Some(Self {
            samples: samples?,
            lists,
        })
    }

    fn children(file: &[u8], range: Range<usize>) -> Option<Vec<([u8; 4], Range<usize>)>> {
        let mut children = Vec::new();
        let mut at = range.start;
        while at + 8 <= range.end {
            let name = *file.get(at..)?.first_chunk()?;
            let length = u32_at(file, at + 4)? as usize;
            let end = (at + 8).checked_add(length)?;
            if end > range.end {
                return None;
            }
            children.push((name, at + 8..end));
            // A chunk of odd length has a zero after it, which some programs
            // leave out.
            let has_padding = length % 2 == 1 && end < range.end && file[end] == 0;
            at = end + usize::from(has_padding);
        }
        Some(children)
    }

    fn records<'a, const SIZE: usize>(
        &self,
        file: &'a [u8],
        name: &[u8; 4],
    ) -> Option<&'a [[u8; SIZE]]> {
        let (records, _) = file.get(self.lists.get(name)?.clone())?.as_chunks();
        Some(records)
    }

    fn parse(self, file: &[u8]) -> Option<SoundBank> {
        let preset_zones = self.zones(file, [b"pbag", b"pgen", b"pmod"])?;
        let instrument_zones = self.zones(file, [b"ibag", b"igen", b"imod"])?;
        // The last record of each list only marks the end.
        let presets = self.records::<38>(file, b"phdr")?.windows(2).map(|pair| {
            Some(Preset {
                program: u16_at(&pair[0], 20)?,
                bank: u16_at(&pair[0], 22)?,
                zones: zone_range(u16_at(&pair[0], 24)?, u16_at(&pair[1], 24)?, &preset_zones)?,
            })
        });
        let instruments = self.records::<22>(file, b"inst")?.windows(2).map(|pair| {
            zone_range(
                u16_at(&pair[0], 20)?,
                u16_at(&pair[1], 20)?,
                &instrument_zones,
            )
        });
        let (_, headers) = self.records::<46>(file, b"shdr")?.split_last()?;
        let headers = headers.iter().map(SampleHeader::read);
        Some(SoundBank {
            file: Cow::Borrowed(&[]),
            presets: presets.collect::<Option<_>>()?,
            instruments: instruments.collect::<Option<_>>()?,
            headers: headers.collect::<Option<_>>()?,
            samples: self.samples,
            preset_zones,
            instrument_zones,
            unpacked: HashMap::new(),
        })
    }

    fn zones(
        &self,
        file: &[u8],
        [bags, generators, modulators]: [&[u8; 4]; 3],
    ) -> Option<Vec<Zone>> {
        let generators = self.records::<4>(file, generators)?;
        let modulators = self.records::<10>(file, modulators)?;
        let range = |pair: &[[u8; 4]], at| {
            Some(usize::from(u16_at(&pair[0], at)?)..usize::from(u16_at(&pair[1], at)?))
        };
        self.records::<4>(file, bags)?
            .windows(2)
            .map(|pair| {
                let generators = generators.get(range(pair, 0)?)?.iter();
                let modulators = modulators.get(range(pair, 2)?)?.iter();
                Some(Zone {
                    generators: generators
                        .map(|[a, b, c, d]| {
                            (u16::from_le_bytes([*a, *b]), i16::from_le_bytes([*c, *d]))
                        })
                        .collect(),
                    modulators: modulators.map(Modulator::read).collect(),
                })
            })
            .collect()
    }
}

fn zone_range(start: u16, end: u16, zones: &[Zone]) -> Option<Range<usize>> {
    let range = usize::from(start)..usize::from(end);
    zones.get(range.clone()).map(|_| range)
}

impl SampleHeader {
    fn read(record: &[u8; 46]) -> Option<Self> {
        let position = |at| u32_at(record, at).map(|position| position as usize);
        let (start, end) = (position(20)?, position(24)?);
        // SF3 marks a compressed sample with this bit. Its loop then counts
        // from the start of the sample instead of the start of the file.
        let compressed = u16_at(record, 44)? & 0x10 != 0;
        let from = if compressed { 0 } else { start };
        Some(Self {
            start,
            end,
            loop_start: position(28)?.saturating_sub(from),
            loop_end: position(32)?.saturating_sub(from),
            rate: u32_at(record, 36)?,
            key: record[40],
            correction: record[41].cast_signed(),
            compressed,
        })
    }
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}
