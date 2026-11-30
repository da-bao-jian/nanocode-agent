//! Prompt recipes from "Effective Swarm Riding for Engineers" (Paradigm, 2026-11-20).
//!
//! Each recipe turns a short target ("the order matcher in src/matcher.rs") into the
//! ambitious, measurable goal wording that the article recommends.

pub struct Recipe {
    pub name: &'static str,
    pub summary: &'static str,
    template: &'static str,
}

impl Recipe {
    pub fn render(&self, target: &str) -> String {
        self.template.replace("{target}", target.trim())
    }
}

pub const RECIPES: &[Recipe] = &[
    Recipe {
        name: "10x",
        summary: "Make it 10x faster: measure, then redesign for IO, memory and CPU",
        template: "Make {target} 10x faster. Measure first: write or find a benchmark that reflects \
real use and record the baseline. Then measure and redesign for optimal IO, memory and CPU \
use. Keep every existing test passing. Report before and after numbers from the same benchmark.",
    },
    Recipe {
        name: "difftest",
        summary: "Differentially test against a reference and close all gaps",
        template: "Differentially test {target} and close all gaps. Build a harness that feeds the \
same generated inputs to both sides and compares outputs. Fix every difference in our code \
(not in the reference), and keep the harness in the repo so it can run again.",
    },
    Recipe {
        name: "state-machines",
        summary: "Encode implicit state machines in the type system",
        template: "Find all implicit state machines in {target}, encode all correct states in the \
type system, and eliminate bug categories at compile time. Invalid transitions must not compile.",
    },
    Recipe {
        name: "lock-free",
        summary: "Replace shared mutable state with lock-free or actor designs",
        template: "Find shared state patterns in {target} and replace them with lock-free \
alternatives using the actor pattern. Measure contention before and after.",
    },
    Recipe {
        name: "join",
        summary: "Run independent sequential async calls concurrently",
        template: "Find all sequential async calls in {target} that do not depend on each other and \
run them concurrently (for example tokio::join! or Promise.all). Keep error handling the same.",
    },
    Recipe {
        name: "otel",
        summary: "Add OpenTelemetry and measure bottlenecks end to end",
        template: "Add OpenTelemetry observability to {target} and measure all bottlenecks end to \
end by component. Report the top bottlenecks with numbers.",
    },
    Recipe {
        name: "tigerstyle",
        summary: "Reimplement with TigerStyle (assertions, explicit limits, simple control flow)",
        template: "Using TigerStyle, reimplement {target}: assertions on every invariant, explicit \
upper bounds on loops and queues, static allocation where possible, and simple control flow. \
Keep the public behavior the same and prove it with tests.",
    },
    Recipe {
        name: "dst",
        summary: "Add deterministic simulation tests that hunt for bugs",
        template: "Introduce deterministic simulation tests for {target}: run the system under a \
seeded simulator that controls time, IO and scheduling, inject faults, and check invariants. \
Make every failure reproducible from its seed. Hunt for bugs with many seeds and fix what you \
find.",
    },
];

pub fn find(name: &str) -> Option<&'static Recipe> {
    RECIPES.iter().find(|recipe| recipe.name == name)
}
