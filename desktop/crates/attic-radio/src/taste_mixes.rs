//! Daily taste mixes: played and liked songs clustered by embedding into three to five mixes,
//! topped up with songs you rarely play that sound like the group. Ported from `home/TasteMixes.kt`
//! and `home/MixCache.kt`.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// Mix size used by smart shuffle: two familiar songs, then one discovery.
const EVERY: usize = 3;

/// Kotlin's seeded `Random`, so a day gives the same picks here as it does in the app. Kotlin 2.4
/// seeds `Random(seed)` with Marsaglia's xorwow generator and discards its first 64 values.
#[derive(Clone, Debug)]
pub struct KotlinRandom {
    x: i32,
    y: i32,
    z: i32,
    w: i32,
    v: i32,
    addend: i32,
}

impl KotlinRandom {
    /// Seeds the generator with the same two halves of a `Long` Kotlin uses.
    pub fn new(seed: i64) -> Self {
        let x = seed as i32;
        let y = (seed >> 32) as i32;
        let mut random = Self {
            x,
            y,
            z: 0,
            w: 0,
            v: !x,
            addend: (x << 10) ^ ((y as u32) >> 4) as i32,
        };
        for _ in 0..64 {
            random.next_int();
        }
        random
    }

    fn next_int(&mut self) -> i32 {
        let mut t = self.x;
        t ^= ((t as u32) >> 2) as i32;
        self.x = self.y;
        self.y = self.z;
        self.z = self.w;
        let v0 = self.v;
        self.w = v0;
        t = (t ^ (t << 1)) ^ v0 ^ (v0 << 4);
        self.v = t;
        self.addend = self.addend.wrapping_add(362_437);
        t.wrapping_add(self.addend)
    }

    fn next_bits(&mut self, bit_count: u32) -> i32 {
        if bit_count == 0 {
            return 0;
        }
        let mask = if bit_count >= 32 {
            -1
        } else {
            ((1i64 << bit_count) - 1) as i32
        };
        ((self.next_int() as u32) >> (32 - bit_count)) as i32 & mask
    }

    /// A float in `[0, 1)`, from the top 24 bits, as Kotlin's `nextFloat` does.
    pub fn next_float(&mut self) -> f32 {
        self.next_bits(24) as f32 / 16_777_216.0f32
    }

    /// A double in `[0, 1)`, from 26 and 27 bits, as Kotlin's `nextDouble` does.
    pub fn next_double(&mut self) -> f64 {
        let high = self.next_bits(26) as i64;
        let low = self.next_bits(27) as i64;
        ((high << 27) + low) as f64 / (1i64 << 53) as f64
    }

    /// A value in `0..until`, with Kotlin's rejection sampling for bounds that aren't powers of two.
    pub fn next_int_until(&mut self, until: usize) -> usize {
        let n = until as i32;
        if n <= 0 {
            return 0;
        }
        if (n as u32).is_power_of_two() {
            return self.next_bits(31 - n.leading_zeros()) as usize;
        }
        loop {
            let bits = ((self.next_int() as u32) >> 1) as i32;
            let value = bits % n;
            if bits.wrapping_sub(value).wrapping_add(n - 1) >= 0 {
                return value as usize;
            }
        }
    }
}

/// Fisher-Yates in Kotlin's direction: from the last position down to one.
pub(crate) fn shuffle_with<T>(items: &mut [T], random: &mut KotlinRandom) {
    for i in (1..items.len()).rev() {
        let j = random.next_int_until(i + 1);
        items.swap(i, j);
    }
}

/// One song as taste mixes need it. `vector` is unit length, or `None` until analysis reaches it.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub key: String,
    pub vector: Option<Vec<f32>>,
    pub plays: i32,
    pub skips: i32,
    pub liked: bool,
    pub artist_key: Option<String>,
}

impl Song {
    /// Favourites count as three plays.
    pub fn weight(&self) -> i32 {
        self.plays + if self.liked { 3 } else { 0 }
    }
}

/// One mix: its songs in play order, and the artists it is named after, most played first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mix {
    pub keys: Vec<String>,
    pub artist_keys: Vec<String>,
}

/// Spherical k-means over unit vectors: a song joins the centre with the largest dot product, and
/// a centre is the normalised weighted mean of its songs. Four starts by k-means++ keep one unlucky
/// start from merging two sounds. Returns one cluster per vector, or `-1` for every vector when
/// there are none or `k` is not positive.
pub fn cluster<V: AsRef<[f32]>>(
    vectors: &[V],
    weights: &[f32],
    k: usize,
    random: &mut KotlinRandom,
) -> Vec<i32> {
    if vectors.is_empty() || k == 0 {
        return vec![-1; vectors.len()];
    }
    let mut best = None;
    let mut best_score = f32::NEG_INFINITY;
    for _ in 0..RESTARTS {
        let mut centres = initial_centres(vectors, weights, k.min(vectors.len()), random);
        let assignment = refine(vectors, weights, &mut centres);
        // Weighted closeness of every song to its centre: higher is tighter.
        let score = vectors.iter().enumerate().fold(0.0f64, |sum, (i, vector)| {
            sum + (weights[i] * dot(vector.as_ref(), &centres[assignment[i] as usize])) as f64
        }) as f32;
        if score > best_score {
            best_score = score;
            best = Some(assignment);
        }
    }
    best.unwrap_or_else(|| vec![-1; vectors.len()])
}

const MIN_MIXES: usize = 3;
const MAX_MIXES: usize = 5;
const MIX_SIZE: usize = 25;
const MIN_MEMBERS: usize = 4;
const MIN_SEEDS: usize = MIN_MIXES * MIN_MEMBERS;
const SEEDS_PER_MIX: usize = 20;
const MAX_SEEDS: usize = 800;
const MAX_ITERATIONS: usize = 30;
const RESTARTS: usize = 4;
const FAMILIAR: usize = MIX_SIZE - MIX_SIZE / EVERY;
const MIN_SIMILARITY: f32 = 0.62;
const COPY_SIMILARITY: f32 = 0.985;

/// The day's mixes, biggest first. Empty with too few played or liked songs that have been analysed.
pub fn build(songs: &[Song], day: i64) -> Vec<Mix> {
    let mut analysed: Vec<&Song> = songs.iter().filter(|song| song.vector.is_some()).collect();
    analysed.sort_by(|a, b| a.key.cmp(&b.key));
    let mut seeds: Vec<&Song> = analysed
        .iter()
        .copied()
        .filter(|song| song.weight() > 0 && (song.liked || song.skips <= song.plays / 2))
        .collect();
    seeds.sort_by(|a, b| b.weight().cmp(&a.weight()).then_with(|| a.key.cmp(&b.key)));
    seeds.truncate(MAX_SEEDS);
    seeds.sort_by(|a, b| a.key.cmp(&b.key));
    if seeds.len() < MIN_SEEDS {
        return Vec::new();
    }

    let mut random = KotlinRandom::new(day);
    let k = (seeds.len() / SEEDS_PER_MIX).clamp(MIN_MIXES, MAX_MIXES);
    let vectors: Vec<&[f32]> = seeds
        .iter()
        .map(|song| song.vector.as_deref().unwrap_or_default())
        .collect();
    let weights: Vec<f32> = seeds.iter().map(|song| song.weight() as f32).collect();
    let assignment = cluster(&vectors, &weights, k, &mut random);
    let mut groups: Vec<Vec<&Song>> = (0..k)
        .map(|c| {
            seeds
                .iter()
                .enumerate()
                .filter(|(i, _)| assignment[*i] == c as i32)
                .map(|(_, song)| *song)
                .collect()
        })
        .filter(|group: &Vec<&Song>| group.len() >= MIN_MEMBERS)
        .collect();
    groups.sort_by(|a, b| {
        let a_weight: i32 = a.iter().map(|song| song.weight()).sum();
        let b_weight: i32 = b.iter().map(|song| song.weight()).sum();
        b_weight
            .cmp(&a_weight)
            .then_with(|| a[0].key.cmp(&b[0].key))
    });

    let seed_keys: HashSet<&str> = seeds.iter().map(|song| song.key.as_str()).collect();
    let others: Vec<&Song> = analysed
        .iter()
        .copied()
        .filter(|song| {
            !seed_keys.contains(song.key.as_str())
                && (song.skips == 0 || song.skips <= song.plays / 2)
        })
        .collect();
    let mut used: HashSet<String> = HashSet::new();
    groups
        .iter()
        .enumerate()
        .map(|(index, group)| {
            let group_vectors: Vec<&[f32]> = group
                .iter()
                .map(|song| song.vector.as_deref().unwrap_or_default())
                .collect();
            let group_weights: Vec<f32> = group.iter().map(|song| song.weight() as f32).collect();
            let centre = centroid(&group_vectors, &group_weights);
            let mut mix_random = KotlinRandom::new(day.wrapping_mul(31).wrapping_add(index as i64));

            let mut familiar_sorted = group.clone();
            familiar_sorted.sort_by(|a, b| {
                b.weight()
                    .cmp(&a.weight())
                    .then_with(|| {
                        desc_f32(
                            dot(a.vector.as_deref().unwrap_or_default(), &centre),
                            dot(b.vector.as_deref().unwrap_or_default(), &centre),
                        )
                    })
                    .then_with(|| a.key.cmp(&b.key))
            });
            familiar_sorted.truncate(FAMILIAR * 2);
            shuffle_with(&mut familiar_sorted, &mut mix_random);
            let familiar: Vec<&Song> = distinct_copies(&familiar_sorted, &[]);
            let familiar: Vec<&Song> = familiar.into_iter().take(FAMILIAR).collect();

            let wanted = MIX_SIZE - familiar.len();
            let mut discoveries_sorted: Vec<(&Song, f32)> = others
                .iter()
                .copied()
                .filter(|song| !used.contains(&song.key))
                .map(|song| {
                    (
                        song,
                        dot(song.vector.as_deref().unwrap_or_default(), &centre),
                    )
                })
                .filter(|(_, similarity)| *similarity >= MIN_SIMILARITY)
                .collect();
            discoveries_sorted.sort_by(|(a_song, a_sim), (b_song, b_sim)| {
                desc_f32(*a_sim, *b_sim).then_with(|| a_song.key.cmp(&b_song.key))
            });
            discoveries_sorted.truncate(wanted * 2);
            let mut discoveries: Vec<&Song> = discoveries_sorted
                .into_iter()
                .map(|(song, _)| song)
                .collect();
            shuffle_with(&mut discoveries, &mut mix_random);
            let discoveries: Vec<&Song> = distinct_copies(&discoveries, &familiar)
                .into_iter()
                .take(wanted)
                .collect();
            used.extend(discoveries.iter().map(|song| song.key.clone()));

            Mix {
                keys: interleave(&familiar, &discoveries)
                    .into_iter()
                    .map(|song| song.key.clone())
                    .collect(),
                artist_keys: top_artists(group),
            }
        })
        .collect()
}

/// The one or two artists each mix is named after, so two mixes don't open with the same name.
pub fn name_artists(mixes: &[Mix]) -> Vec<Vec<String>> {
    let mut leads: HashSet<String> = HashSet::new();
    mixes
        .iter()
        .map(|mix| {
            let lead = mix
                .artist_keys
                .iter()
                .find(|artist| !leads.contains(*artist))
                .or_else(|| mix.artist_keys.first())
                .cloned();
            let Some(lead) = lead else {
                return Vec::new();
            };
            leads.insert(lead.clone());
            let second = mix
                .artist_keys
                .iter()
                .find(|artist| **artist != lead)
                .cloned();
            match second {
                Some(second) => vec![lead, second],
                None => vec![lead],
            }
        })
        .collect()
}

fn top_artists(group: &[&Song]) -> Vec<String> {
    let mut by_artist: HashMap<&str, i32> = HashMap::new();
    for song in group.iter().filter(|song| song.artist_key.is_some()) {
        let artist = song.artist_key.as_deref().unwrap_or_default();
        *by_artist.entry(artist).or_default() += song.weight();
    }
    let mut artists: Vec<(&str, i32)> = by_artist.into_iter().collect();
    artists.sort_by(|(a_key, a_weight), (b_key, b_weight)| {
        b_weight.cmp(a_weight).then_with(|| a_key.cmp(b_key))
    });
    artists
        .into_iter()
        .take(3)
        .map(|(key, _)| key.to_string())
        .collect()
}

/// Leaves out any song that is a copy of one already chosen.
fn distinct_copies<'a>(songs: &[&'a Song], chosen: &[&Song]) -> Vec<&'a Song> {
    let mut out: Vec<&Song> = Vec::new();
    for song in songs {
        let vector = song.vector.as_deref().unwrap_or_default();
        if chosen
            .iter()
            .chain(out.iter())
            .all(|other| dot(other.vector.as_deref().unwrap_or_default(), vector) < COPY_SIMILARITY)
        {
            out.push(song);
        }
    }
    out
}

/// Two familiar songs, then one discovery, starting with the familiar songs.
fn interleave<'a>(base: &[&'a Song], extra: &[&'a Song]) -> Vec<&'a Song> {
    let mut out = Vec::with_capacity(base.len() + extra.len());
    let mut picks = extra.iter();
    for (index, item) in base.iter().enumerate() {
        out.push(*item);
        if (index + 1) % (EVERY - 1) == 0
            && let Some(pick) = picks.next()
        {
            out.push(*pick);
        }
    }
    out.extend(picks);
    out
}

fn refine<V: AsRef<[f32]>>(vectors: &[V], weights: &[f32], centres: &mut [Vec<f32>]) -> Vec<i32> {
    let mut assignment = vec![-1i32; vectors.len()];
    for _ in 0..MAX_ITERATIONS {
        let mut changed = false;
        for (i, vector) in vectors.iter().enumerate() {
            let mut best = 0;
            let mut best_dot = f32::NEG_INFINITY;
            for (c, centre) in centres.iter().enumerate() {
                let similarity = dot(vector.as_ref(), centre);
                if similarity > best_dot {
                    best_dot = similarity;
                    best = c;
                }
            }
            if best as i32 != assignment[i] {
                assignment[i] = best as i32;
                changed = true;
            }
        }
        if !changed {
            break;
        }
        for (c, centre) in centres.iter_mut().enumerate() {
            let members: Vec<usize> = (0..vectors.len())
                .filter(|&i| assignment[i] == c as i32)
                .collect();
            // An emptied centre stays where it was; the mix it would have made is dropped as too small.
            if !members.is_empty() {
                let member_vectors: Vec<&[f32]> =
                    members.iter().map(|&i| vectors[i].as_ref()).collect();
                let member_weights: Vec<f32> = members.iter().map(|&i| weights[i]).collect();
                *centre = centroid(&member_vectors, &member_weights);
            }
        }
    }
    assignment
}

/// k-means++: the first centre at random by weight, each next one far from those already chosen.
fn initial_centres<V: AsRef<[f32]>>(
    vectors: &[V],
    weights: &[f32],
    k: usize,
    random: &mut KotlinRandom,
) -> Vec<Vec<f32>> {
    let mut centres = vec![vectors[weighted(weights, random)].as_ref().to_vec()];
    while centres.len() < k {
        // 1 - cos is half the squared distance between unit vectors.
        let far: Vec<f32> = vectors
            .iter()
            .enumerate()
            .map(|(i, vector)| {
                let closest = centres
                    .iter()
                    .map(|centre| dot(vector.as_ref(), centre))
                    .fold(f32::NEG_INFINITY, f32::max);
                weights[i] * (1.0f32 - closest).max(0.0f32)
            })
            .collect();
        let total: f32 = far.iter().copied().sum();
        let index = if total > 0.0f32 {
            weighted(&far, random)
        } else {
            random.next_int_until(vectors.len())
        };
        centres.push(vectors[index].as_ref().to_vec());
    }
    centres
}

fn weighted(weights: &[f32], random: &mut KotlinRandom) -> usize {
    let total: f32 = weights.iter().copied().sum();
    if total <= 0.0f32 {
        return random.next_int_until(weights.len());
    }
    let mut target = random.next_float() * total;
    for (i, weight) in weights.iter().enumerate() {
        target -= *weight;
        if target <= 0.0f32 {
            return i;
        }
    }
    weights.len() - 1
}

fn centroid(vectors: &[&[f32]], weights: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0f32; vectors.first().map_or(0, |vector| vector.len())];
    for (vector, weight) in vectors.iter().zip(weights) {
        for (value, out_value) in vector.iter().zip(out.iter_mut()) {
            *out_value += *value * *weight;
        }
    }
    let norm = out
        .iter()
        .fold(0.0f32, |sum, value| sum + *value * *value)
        .sqrt();
    if norm > 0.0f32 {
        for value in &mut out {
            *value /= norm;
        }
    }
    out
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).fold(0.0f32, |sum, (x, y)| sum + *x * *y)
}

fn desc_f32(a: f32, b: f32) -> Ordering {
    b.partial_cmp(&a).unwrap_or(Ordering::Equal)
}

/// The day's taste mixes as saved between launches. `seeds` is how many played or liked analysed
/// songs they were built from, so a day that had too few is built again once more are analysed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MixCache {
    pub day: i64,
    pub seeds: usize,
    pub mixes: Vec<Mix>,
}

impl MixCache {
    const VERSION: &'static str = "1";
    const FIELD: char = '\u{001e}';
    const ITEM: char = '\u{001f}';

    /// True when today's mixes still stand: same day, and not an empty answer that more analysis
    /// could change.
    pub fn is_current(&self, today: i64, seeds_now: usize) -> bool {
        self.day == today && (!self.mixes.is_empty() || seeds_now == self.seeds)
    }

    /// Encodes the cache with separators no file path or artist name contains.
    pub fn encode(&self) -> String {
        let mut out = format!(
            "{}{}{}{}{}",
            Self::VERSION,
            Self::FIELD,
            self.day,
            Self::FIELD,
            self.seeds
        );
        for mix in &self.mixes {
            out.push('\n');
            out.push_str(&mix.artist_keys.join(&Self::ITEM.to_string()));
            out.push(Self::FIELD);
            out.push_str(&mix.keys.join(&Self::ITEM.to_string()));
        }
        out
    }

    /// `None` for anything this version didn't write, so the mixes are simply built again.
    pub fn decode(text: &str) -> Option<Self> {
        let lines = split_char(text, '\n');
        let head = split_char(&lines[0], Self::FIELD);
        if head.len() != 3 || head[0] != Self::VERSION {
            return None;
        }
        let day = head[1].parse::<i64>().ok()?;
        let seeds = head[2].parse::<usize>().ok()?;
        let mut mixes = Vec::new();
        for line in lines.iter().skip(1) {
            let parts = split_char(line, Self::FIELD);
            if parts.len() != 2 {
                return None;
            }
            mixes.push(Mix {
                keys: items(&parts[1], Self::ITEM),
                artist_keys: items(&parts[0], Self::ITEM),
            });
        }
        Some(Self { day, seeds, mixes })
    }
}

/// Kotlin's `String.split(char)`: empty fields, including a trailing one, are kept.
fn split_char(text: &str, separator: char) -> Vec<String> {
    text.split(separator).map(str::to_string).collect()
}

fn items(text: &str, separator: char) -> Vec<String> {
    if text.is_empty() {
        Vec::new()
    } else {
        split_char(text, separator)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIMS: usize = 128;

    /// A unit vector on an axis, with a wobble on one of the spare axes (8 and up) so no two songs
    /// are copies, and a nudge along axis 7 to set unplayed songs a little apart.
    fn near(axis: usize, nudge: f32, jitter: usize) -> Vec<f32> {
        let mut vector = vec![0.0f32; DIMS];
        vector[axis] = 1.0;
        vector[7] += nudge;
        vector[8 + jitter % (DIMS - 8)] += 0.25;
        let norm = (vector
            .iter()
            .fold(0.0f64, |sum, value| sum + (*value as f64) * (*value as f64)))
        .sqrt() as f32;
        vector.iter_mut().for_each(|value| *value /= norm);
        vector
    }

    fn group(name: &str, axis: usize, count: usize) -> Vec<Song> {
        group_with(name, axis, count, 3, |_| format!("{name}-artist"))
    }

    fn group_with(
        name: &str,
        axis: usize,
        count: usize,
        plays: i32,
        artist: impl Fn(usize) -> String,
    ) -> Vec<Song> {
        (0..count)
            .map(|i| Song {
                key: format!("{name}{i}"),
                vector: Some(near(axis, 0.0, i)),
                plays: plays + (i as i32 % 4),
                skips: 0,
                liked: false,
                artist_key: Some(artist(i)),
            })
            .collect()
    }

    fn unplayed(key: &str, axis: usize, jitter: usize) -> Song {
        Song {
            key: key.to_string(),
            vector: Some(near(axis, 0.3, jitter)),
            plays: 0,
            skips: 0,
            liked: false,
            artist_key: Some("other".to_string()),
        }
    }

    fn group_of(key: &str) -> &str {
        &key[..key.find(|c: char| !c.is_alphabetic()).unwrap_or(key.len())]
    }

    fn shuffled<T>(mut items: Vec<T>, seed: i64) -> Vec<T> {
        let mut random = KotlinRandom::new(seed);
        shuffle_with(&mut items, &mut random);
        items
    }

    #[test]
    fn no_embeddings_means_no_mixes() {
        let songs: Vec<Song> = (0..40)
            .map(|i| Song {
                key: format!("s{i}"),
                vector: None,
                plays: 5,
                skips: 0,
                liked: true,
                artist_key: Some("a".to_string()),
            })
            .collect();
        assert!(build(&songs, 1).is_empty());
    }

    #[test]
    fn too_few_played_songs_means_no_mixes() {
        let mut songs = group("a", 0, 4);
        songs.extend(group("b", 1, 4));
        songs.extend(group("c", 2, 3));
        songs.extend((0..30).map(|i| unplayed(&format!("u{i}"), i % 3, i)));
        assert!(build(&songs, 1).is_empty());
    }

    #[test]
    fn an_empty_library_means_no_mixes() {
        assert!(build(&[], 1).is_empty());
    }

    #[test]
    fn songs_that_sound_alike_end_up_in_one_mix() {
        let mut songs = group("a", 0, 8);
        songs.extend(group("b", 1, 8));
        songs.extend(group("c", 2, 8));
        let mixes = build(&songs, 3);
        assert_eq!(3, mixes.len());
        for mix in &mixes {
            let groups: HashSet<&str> = mix.keys.iter().map(|key| group_of(key)).collect();
            assert_eq!(1, groups.len(), "one mix, one group: {:?}", mix.keys);
            assert_eq!(8, mix.keys.len());
        }
        let groups: HashSet<&str> = mixes.iter().map(|mix| group_of(&mix.keys[0])).collect();
        assert_eq!(HashSet::from(["a", "b", "c"]), groups);
    }

    #[test]
    fn the_same_day_gives_the_same_mixes_whatever_the_input_order() {
        let mut songs = group("a", 0, 12);
        songs.extend(group("b", 1, 12));
        songs.extend(group("c", 2, 12));
        songs.extend(group("d", 3, 12));
        songs.extend((0..40).map(|i| unplayed(&format!("u{i}"), i % 4, i)));
        let first = build(&songs, 20_415);
        let again = build(&shuffled(songs, 7), 20_415);
        assert_eq!(first, again);
        assert!(!first.is_empty());
    }

    #[test]
    fn clustering_is_deterministic_for_a_seed() {
        let vectors: Vec<Vec<f32>> = (0..30).map(|i| near(i % 3, 0.0, i)).collect();
        let weights: Vec<f32> = (0..30).map(|i| 1.0 + (i % 3) as f32).collect();
        let a = cluster(&vectors, &weights, 3, &mut KotlinRandom::new(42));
        let b = cluster(&vectors, &weights, 3, &mut KotlinRandom::new(42));
        assert_eq!(a, b);
        for i in 0..vectors.len() {
            assert_eq!(a[i % 3], a[i]);
        }
    }

    #[test]
    fn more_listening_gives_more_mixes_up_to_five() {
        let mut songs = Vec::new();
        for axis in 0..6 {
            songs.extend(group_with(
                &format!("g{}", (b'a' + axis as u8) as char),
                axis,
                20,
                3,
                |_| "artist".to_string(),
            ));
        }
        let mixes = build(&songs, 1);
        // 20 seeds per group gives 120, so five mixes; the cap is five.
        assert_eq!(5, mixes.len());
    }

    #[test]
    fn a_mix_is_topped_up_with_unplayed_songs_that_sound_like_it() {
        let mut songs = group("a", 0, 6);
        songs.extend(group("b", 1, 6));
        songs.extend(group("c", 2, 6));
        songs.extend((0..5).map(|i| unplayed(&format!("nearA{i}"), 0, i)));
        songs.extend((0..5).map(|i| unplayed(&format!("far{i}"), 5, i)));
        let mixes = build(&songs, 1);
        let mix_a = mixes
            .iter()
            .find(|mix| mix.keys.iter().any(|key| key.starts_with('a')))
            .unwrap();
        assert!(mix_a.keys.iter().any(|key| key.starts_with("nearA")));
        assert!(
            mixes
                .iter()
                .flat_map(|mix| mix.keys.iter())
                .all(|key| !key.starts_with("far"))
        );
    }

    fn twenty_each_with_unplayed() -> Vec<Song> {
        let mut songs = group("a", 0, 20);
        songs.extend(group("b", 1, 20));
        songs.extend(group("c", 2, 20));
        songs.extend((0..90).map(|i| unplayed(&format!("u{i}"), i % 3, i)));
        songs
    }

    #[test]
    fn no_song_is_in_two_mixes_and_no_mix_is_longer_than_twenty_five() {
        let mixes = build(&twenty_each_with_unplayed(), 5);
        let all: Vec<&String> = mixes.iter().flat_map(|mix| mix.keys.iter()).collect();
        let distinct: HashSet<&String> = all.iter().copied().collect();
        assert_eq!(all.len(), distinct.len());
        assert!(mixes.iter().all(|mix| mix.keys.len() <= 25));
        assert!(mixes.iter().all(|mix| mix.keys.len() == 25));
    }

    #[test]
    fn about_one_song_in_three_is_a_discovery() {
        let mix = build(&twenty_each_with_unplayed(), 5).remove(0);
        let pattern: Vec<bool> = mix
            .keys
            .iter()
            .take(3)
            .map(|key| key.starts_with('u'))
            .collect();
        assert_eq!(vec![false, false, true], pattern);
        assert_eq!(
            25 / 3,
            mix.keys.iter().filter(|key| key.starts_with('u')).count()
        );
    }

    #[test]
    fn songs_you_mostly_skip_dont_shape_the_mixes() {
        let mut songs = group("a", 0, 6);
        songs.extend(group("b", 1, 6));
        songs.extend(group("c", 2, 6));
        songs.extend((0..20).map(|i| Song {
            key: format!("skip{i}"),
            vector: Some(near(4, 0.0, i)),
            plays: 2,
            skips: 9,
            liked: false,
            artist_key: Some("s".to_string()),
        }));
        let mixes = build(&songs, 1);
        assert!(
            mixes
                .iter()
                .flat_map(|mix| mix.keys.iter())
                .all(|key| !key.starts_with("skip"))
        );
    }

    #[test]
    fn favourites_count_without_plays() {
        let liked = |name: &str, axis: usize| {
            (0..5)
                .map(|i| Song {
                    key: format!("{name}{i}"),
                    vector: Some(near(axis, 0.0, i)),
                    plays: 0,
                    skips: 0,
                    liked: true,
                    artist_key: Some(name.to_string()),
                })
                .collect::<Vec<Song>>()
        };
        let mut songs = liked("a", 0);
        songs.extend(liked("b", 1));
        songs.extend(liked("c", 2));
        assert_eq!(3, build(&songs, 1).len());
    }

    #[test]
    fn a_mix_is_named_after_its_most_played_artists() {
        let mut songs = group_with("a", 0, 9, 3, |i| {
            if i < 5 {
                "rahman".to_string()
            } else {
                "anirudh".to_string()
            }
        });
        songs.extend(group("b", 1, 6));
        songs.extend(group("c", 2, 6));
        let mix_a = build(&songs, 1)
            .into_iter()
            .find(|mix| mix.keys.iter().any(|key| key.starts_with('a')))
            .unwrap();
        assert_eq!(vec!["rahman", "anirudh"], mix_a.artist_keys[..2]);
    }

    #[test]
    fn two_mixes_dont_open_with_the_same_artist() {
        let mixes = vec![
            Mix {
                keys: vec!["x".to_string()],
                artist_keys: vec!["rahman".to_string(), "anirudh".to_string()],
            },
            Mix {
                keys: vec!["y".to_string()],
                artist_keys: vec!["rahman".to_string(), "ilaiyaraaja".to_string()],
            },
            Mix {
                keys: vec!["z".to_string()],
                artist_keys: vec!["rahman".to_string()],
            },
        ];
        let named = name_artists(&mixes);
        let names: Vec<Vec<&str>> = named
            .iter()
            .map(|artists| artists.iter().map(String::as_str).collect())
            .collect();
        assert_eq!(
            vec![
                vec!["rahman", "anirudh"],
                vec!["ilaiyaraaja", "rahman"],
                vec!["rahman"],
            ],
            names
        );
    }

    #[test]
    fn round_trips_a_mix_cache() {
        let cache = MixCache {
            day: 20_415,
            seeds: 312,
            mixes: vec![
                Mix {
                    keys: vec![
                        "Music/Tamil/Aaruyire.mp3".to_string(),
                        "Music/Hindi/Kun Faya Kun.flac".to_string(),
                    ],
                    artist_keys: vec!["a. r. rahman".to_string(), "anirudh".to_string()],
                },
                Mix {
                    keys: vec!["Music/Phonk/GHOST!.mp3".to_string()],
                    artist_keys: Vec::new(),
                },
            ],
        };
        assert_eq!(Some(cache.clone()), MixCache::decode(&cache.encode()));
        let empty = MixCache {
            day: 20_415,
            seeds: 3,
            mixes: Vec::new(),
        };
        assert_eq!(Some(empty.clone()), MixCache::decode(&empty.encode()));
        assert!(cache.is_current(20_415, 400));
        assert!(!cache.is_current(20_416, 312));
        assert!(empty.is_current(20_415, 3));
        assert!(!empty.is_current(20_415, 14));
    }

    #[test]
    fn anything_else_is_not_a_mix_cache() {
        assert!(MixCache::decode("").is_none());
        assert!(MixCache::decode("2\u{001e}20415\u{001e}3").is_none());
        assert!(MixCache::decode("1\u{001e}today\u{001e}3").is_none());
        let cache = MixCache {
            day: 20_415,
            seeds: 312,
            mixes: vec![Mix {
                keys: vec!["a".to_string()],
                artist_keys: Vec::new(),
            }],
        };
        assert!(MixCache::decode(&format!("{}\nhalf a line", cache.encode())).is_none());
    }
}
