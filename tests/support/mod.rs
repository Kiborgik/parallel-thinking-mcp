use parallel_thinking::archive::{Archive, HistoryFilter};

pub fn completions(archive: &Archive, now: u64) -> usize {
    let stats = archive.stats(&HistoryFilter::default(), now);
    stats.unwrap().completions
}
