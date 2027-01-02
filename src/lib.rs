//! Selective reconstructive memory for an LLM entity.
//!
//! An LLM maps context to the next token. SelMem does not store a taller log.
//! It selects, reconstructs, and consolidates lived traces. History-dependent
//! individuality and creativity are experimental goals, not established results.
//!
//! The mouth never reads the archive. It sees gist, core, schema, affect,
//! fidelity, confidence, mood, living axioms, and schema centers.
//!
//! # Loop
//!
//! [`SelectiveMemory::live_with`] encodes. [`SelectiveMemory::remember`] and
//! [`SelectiveMemory::speak`] reconstruct. [`SelectiveMemory::sleep`] consolidates.
//! [`SelectiveMemory::save`] is a vault dump, not the memory. The organ lives in
//! [`MemoryStore`].
//!
//! Deep sleep runs when new Selfhood hours or charge clear the budget:
//! weather, confabulation, ladder, centers, rewrite, merge, release.
//! Otherwise the night is weather, confabulation, and release.
//! [`SelectiveMemory::sleep_deep`] forces the full night.
//!
//! # Persistence
//!
//! A path ending in `.db`, `.sqlite`, or `.sqlite3` uses system `libsqlite3`.
//! Anything else is a `SELMEM1` file. Both backends share one snapshot.
//! A cwd `.selmem` file is runtime config, not a vault.
//!
//! # Elsewhere
//!
//! The claim and the benches live in the repo, not on this page:
//! [whitepaper](https://github.com/jbsalles/Selmem/blob/main/WHITEPAPER.md),
//! [layout](https://github.com/jbsalles/Selmem/blob/main/ARCHITECTURE.md),
//! [knobs](https://github.com/jbsalles/Selmem/blob/main/PARAMETERS.md).
//!
//! # Example
//!
//! ```
//! use selmem::{EncodeInput, EntityProfile, SelectiveMemory};
//!
//! let mut organ = SelectiveMemory::new(EntityProfile::new("ada"));
//! organ.live_with(EncodeInput::new(
//!     "the meeting was cancelled after the work was delivered",
//! ));
//! organ.sleep();
//! let _ = organ.remember("the meeting");
//! ```

#![warn(rustdoc::broken_intra_doc_links)]

#[doc(hidden)]
pub mod config;
#[doc(hidden)]
pub mod core;
#[doc(hidden)]
pub mod dream;
#[doc(hidden)]
pub mod encode;
#[doc(hidden)]
pub mod lexicon;
#[doc(hidden)]
pub mod net;
#[doc(hidden)]
pub mod persist;
#[doc(hidden)]
pub mod recall;

pub mod experiment_support;
pub mod util;

mod engine;
pub use core::creative::{
    ActivationAudit, CreativeDynamics, CreativeHypothesis, CreativeIntent, CreativeOperation,
    CreativePreference, CreativeStats, MemoryMechanisms, MemoryProfile, NarrativeSearch,
};
pub use core::self_model::{
    ActionChoice, ActionEffect, ActionLearning, Appraisal, ContextFacet, ScopeStatus, SelfEvidence,
    SelfMemory, SelfPolicy, SelfRole,
};
pub use engine::creative::{CreativePlan, CreativeRequest, CreativeStrategy, IncubationReport};

pub use config::Config;
pub use core::index::ScalabilityOptions;
pub use core::model::{
    advance_hours, clock_scale, now_secs, set_clock_scale, ArchiveRecord, Attribution, AxiomLayer,
    Channel, DriftEvent, DriftKind, EvidenceOrigin, IdentityAxiom, InterpretationStamp,
    MemoryClock, MemoryOperation, MemoryTrace, Mood, OrganCut, RealityAnchor, RecallTally,
    RecalledMemory, SchemaCenter, SemanticCore, TraceStatus,
};
#[doc(inline)]
pub use core::profile::EntityProfile;
pub use core::profile::Voice;
#[doc(inline)]
pub use core::store::MemoryStore;
pub use core::talk::{TalkTurn, WorkingTalk, ACTIVE_GAP_SECS, MAX_SESSION_SECS};
pub use core::tracked::TrackedMap;
pub use dream::incremental::SleepStep;
pub use dream::singularite::distance as singularity_distance;
pub use dream::{
    detail_retention, evaluate_budget, fingerprint, seed_anchor, stability_days, DreamReport,
    Fingerprint, NightKind, NIGHT_PASSES, SHALLOW_PASSES,
};
pub use encode::embed::{cosine, EmbedLog, Embedder, EmbeddingResult, HashEmbedder, HttpEmbedder};
#[doc(inline)]
pub use encode::EncodeInput;
pub use encode::{
    accept_core, encode_with_parts, lossless_parts, measure_congruence, needs_split,
    parse_segment_reply, segment_facts, split_event, EncodeDecision,
};
#[doc(inline)]
pub use engine::{SelectiveMemory, SleepProfile};
pub use net::api;
pub use recall::retrieve::context::balanced::{CreativeDelivery, DepthPolicy};
pub use recall::retrieve::context::focus::{
    CreativeFocus, CreativeTransform, FocusedContext, FocusedPool,
};
pub use recall::retrieve::context::{CreativeContext, CreativePolicy, CreativePool};
pub use recall::retrieve::{CreativeAudit, CreativeMode, CreativeRoute, RecallPass};
pub use recall::stance::{charged_mood, is_charged, isolated_stance, query_hits_episode};
pub use recall::{
    CreativePairDecision, FailurePolicy, HttpNarrator, HttpScorer, LlmCallLog, Narrator,
    NullScorer, PropositionLabel, PropositionScorer, RecallBias, RecallIntent, RecallWrite,
    RetrievalDump, RuleNarrator, SpeakOnlyHttp,
};
pub use HttpNarrator as LLMNarrator;

pub use encode::semantic::{EventSemantics, LexicalInterpreter, SemanticInterpreter};
pub use recall::choice::{ChoiceMode, ChoiceOptions, Influence};
pub use recall::memory_context::{
    MemoryContext, MemoryContextFormat, MemoryContextOptions, MemoryReply, MemoryUse,
};

pub mod normative;
pub use normative::{Modality, NormClause, NormRecord, NormRelation, NormScope, NormativeContext};
