use crate::{
    audio::{Rate, StereoBlock},
    composition::Composition,
    mixer::BusId,
    time::SampleTime,
};

/// Whatever turns music into sound, block by block: the [`Engine`](crate::Engine), or the graph
/// that listeners hear.
pub trait Player {
    /// Produces the next block. `direct` gets the music before each block of it is written, to change
    /// what comes, and the music may be ahead of the sound.
    fn render_with(&mut self, direct: impl FnMut(&mut Composition));

    /// Time of the first sample of the next block.
    fn time(&self) -> SampleTime;

    /// Samples per second of the sound.
    fn rate(&self) -> Rate;

    /// The block rendered last.
    fn output(&self) -> &StereoBlock;

    /// Samples by which the output is late against the music, because effects look ahead.
    fn output_latency(&self) -> usize;

    /// The parts that add up to the main mix before the effects of the master. For the graph, that is
    /// also before the glue.
    fn stems(&self) -> impl Iterator<Item = BusId>;

    /// The block rendered last, of one part.
    fn stem(&self, id: BusId) -> &StereoBlock;

    /// Samples by which the stems are late.
    fn stem_latency(&self) -> usize;

    /// What went wrong since somebody asked last, in words for a developer. Without a mistake in the
    /// program nothing does.
    fn take_faults(&mut self) -> Vec<String> {
        Vec::new()
    }
}
