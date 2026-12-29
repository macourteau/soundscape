use tonemill::profile::Profile;

/// How much a [`Performer`](crate::Performer) spends on the sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// For a listener who hears it as it is computed. It is about twice as fast.
    Live,
    /// For files, which are kept and may take longer.
    File,
}

impl Quality {
    pub(crate) fn profile(self) -> Profile {
        match self {
            // The reverb has 16 echo lines in it, and nodes rest below -100 dB. The saturation is so
            // gentle that nobody hears more than twice the rate.
            Self::Live => {
                let draft = Profile::draft();
                draft.with_oversampling(2).expect("a power of two")
            }
            Self::File => Profile::render(),
        }
    }
}
