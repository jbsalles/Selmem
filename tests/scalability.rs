use selmem::{
    Channel, Embedder, EncodeInput, EntityProfile, HashEmbedder, RecallBias, RecallWrite,
    ScalabilityOptions, SelectiveMemory,
};

fn admit(memory: &mut SelectiveMemory, text: &str) -> String {
    let mut event = EncodeInput::new(text);
    event.channel = Channel::World;
    event.permanence = 1.0;
    event.schema = Some("shared".into());
    memory.live_with(event).trace_id.expect("admitted")
}

#[test]
fn adaptive_recall_is_bounded_and_revalidates_current_trace_state() {
    let mut memory = SelectiveMemory::new(EntityProfile::new("index"));
    memory.set_scalability(ScalabilityOptions {
        candidates_per_lane: 2,
        sparse_links: true,
        weather_budget: 0,
    });
    let target = admit(&mut memory, "Cobalt lantern illuminated the gallery.");
    for i in 0..40 {
        admit(
            &mut memory,
            &format!("Freight parcel {i} arrived at the depot."),
        );
    }
    assert!(
        memory.store.edges.is_empty(),
        "ordinary shared cues must not form a clique"
    );
    let (_, dump) = memory.remember_with(
        "cobalt lantern",
        RecallWrite::ReadOnly,
        RecallBias::Observed,
        &[],
    );
    assert!(dump.candidates.len() < memory.store.traces.len());
    assert!(
        dump.selected.contains(&target),
        "rare lexical cue must survive candidate generation"
    );

    let new = "ultraviolet prism";
    {
        let trace = memory.store.traces.get_mut(&target).unwrap();
        trace.gist = new.into();
        trace.core = new.into();
        trace.reality.claim = new.into();
        trace.semantic.claim = new.into();
        trace.interpretation.statement = new.into();
        trace.cues = vec![new.into()];
        trace.embedding = HashEmbedder.embed(new);
    }
    let (_, dump) = memory.remember_with(new, RecallWrite::ReadOnly, RecallBias::Observed, &[]);
    assert!(dump.selected.contains(&target));
    assert!(memory.suppress(&target));
    let (_, dump) = memory.remember_with(new, RecallWrite::ReadOnly, RecallBias::Observed, &[]);
    assert!(!dump.candidates.iter().any(|c| c.trace_id == target));
    assert!(memory.unsuppress(&target));
    let (_, dump) = memory.remember_with(new, RecallWrite::ReadOnly, RecallBias::Observed, &[]);
    assert!(dump.selected.contains(&target));
    // Intervention diagnostics remain exhaustive (even with adaptive indexing).
    let (_, dump) = memory.remember_with(
        new,
        RecallWrite::ReadOnly,
        RecallBias::ForceMarked,
        &[target.clone()],
    );
    assert!(dump.selected.contains(&target));
}

#[test]
fn sparse_membership_preserves_shared_schema_lineage_without_edges() {
    let mut memory = SelectiveMemory::new(EntityProfile::new("lineage"));
    memory.set_scalability(ScalabilityOptions::adaptive());
    let a = admit(&mut memory, "Cobalt lantern.");
    let b = admit(&mut memory, "Silver compass.");
    // Explicitly share a schema: interpreters may choose a different schema on admission.
    for id in [&a, &b] {
        memory.store.traces.get_mut(id).unwrap().schema = Some("test-family".into());
    }
    assert!(memory.store.lineage(&[a]).contains(&b));
    assert!(memory.store.edges.is_empty());
}

#[test]
fn bounded_weather_advances_the_oldest_due_traces_without_starvation() {
    let mut memory = SelectiveMemory::new(EntityProfile::new("weather")).detach_clock();
    memory.set_scalability(ScalabilityOptions {
        candidates_per_lane: 0,
        sparse_links: true,
        weather_budget: 2,
    });
    for i in 0..5 {
        admit(&mut memory, &format!("Warehouse parcel number {i}."));
    }
    for trace in memory.store.traces.values_mut() {
        trace.last_consolidated_at = None;
    }
    // Exercise only weather, not unrelated belief/merge policies.
    selmem::dream::weather::run(&mut memory.store, &memory.profile);
    assert_eq!(
        memory
            .store
            .traces
            .values()
            .filter(|t| t.last_consolidated_at.is_some())
            .count(),
        2
    );
    selmem::dream::weather::run(&mut memory.store, &memory.profile);
    assert_eq!(
        memory
            .store
            .traces
            .values()
            .filter(|t| t.last_consolidated_at.is_some())
            .count(),
        4
    );
    selmem::dream::weather::run(&mut memory.store, &memory.profile);
    assert_eq!(
        memory
            .store
            .traces
            .values()
            .filter(|t| t.last_consolidated_at.is_some())
            .count(),
        5
    );
}
