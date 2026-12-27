//! Runtime policy, independent of temperament, voice and provider.
use super::CreativeDynamics;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MemoryProfile {
    #[default]
    Adaptive,
    Minimal,
    Experimental,
}

impl MemoryProfile {
    pub fn name(self) -> &'static str {
        match self {
            Self::Adaptive => "adaptive",
            Self::Minimal => "minimal",
            Self::Experimental => "experimental",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "adaptive" => Some(Self::Adaptive),
            "minimal" => Some(Self::Minimal),
            "experimental" => Some(Self::Experimental),
            _ => None,
        }
    }
}

// One list for Rust switches, storage and Claire. The v3 order is part of the codec.
macro_rules! switches {
    ($($key:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct MemoryMechanisms { $(pub $key: bool),+ }
        impl MemoryMechanisms {
            pub fn all() -> Self { Self { $($key: true),+ } }
            pub fn entries(self) -> impl Iterator<Item=(&'static str, bool)> {
                [$( (stringify!($key), self.$key) ),+].into_iter()
            }
            pub fn set(&mut self, key:&str, value:bool) -> Result<(),String> {
                match key {
                    $(stringify!($key) => self.$key = value,)+
                    _ => return Err(format!("unknown mechanism {key}")),
                }
                Ok(())
            }
        }
    }
}
switches! {
    lexical, associative, recursive, propagation, selection, identity, divergence,
    conditional, inhibition, reserve_depth, reconstruct, abstract_relations, recombine,
    curiosity, subjective_surprise, reinforcement, autonomous_rumination,
    intensive_incubation, reactivate, compete, multilevel, select_intent, conversation,
}
impl MemoryMechanisms {
    pub(crate) fn dynamics(self) -> CreativeDynamics {
        CreativeDynamics {
            curiosity: self.curiosity,
            subjective_surprise: self.subjective_surprise,
            reinforcement: self.reinforcement,
            autonomous_rumination: self.autonomous_rumination,
        }
    }
    pub(crate) fn manual(p: CreativeDynamics) -> Self {
        Self {
            curiosity: p.curiosity,
            subjective_surprise: p.subjective_surprise,
            reinforcement: p.reinforcement,
            autonomous_rumination: p.autonomous_rumination,
            ..Self::default()
        }
    }
}

impl super::State {
    pub(crate) fn configure(&mut self, profile: MemoryProfile, switches: MemoryMechanisms) {
        self.profile = profile;
        self.switches = match profile {
            MemoryProfile::Adaptive => MemoryMechanisms::all(),
            MemoryProfile::Minimal => MemoryMechanisms::default(),
            MemoryProfile::Experimental => switches,
        };
        self.policy = self.switches.dynamics();
    }
}
