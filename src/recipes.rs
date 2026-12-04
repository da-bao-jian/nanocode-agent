//! Prompt recipes.
//!
//! Each recipe turns a short target ("the order matcher in src/matcher.rs") into an
//! ambitious, measurable goal. The code recipes come from "Effective Swarm Riding for
//! Engineers" (Paradigm, 2026-11-20). The document recipes apply the same idea to writing
//! and research: the numbers to drive down are claims without a checked source and open
//! review findings.

use crate::store::Kind;

pub struct Recipe {
    pub name: &'static str,
    pub summary: &'static str,
    pub kind: Kind,
    /// The recipe needs web search to do its work (to open cited sources).
    pub web: bool,
    template: &'static str,
}

impl Recipe {
    pub fn render(&self, target: &str) -> String {
        self.template.replace("{target}", target.trim())
    }
}

pub const RECIPES: &[Recipe] = &[
    Recipe {
        name: "fact-check",
        summary: "Check every claim, figure and quotation against its reopened source",
        kind: Kind::Document,
        web: true,
        template: "Fact-check {target}. List every checkable claim, figure, date, quotation and \
attribution in the claim ledger, have its source reopened, and correct the document where the \
source disagrees. The work is done when every claim has a verdict and the document states \
nothing that its source contradicts or does not support. Change only what a finding requires; \
leave style and structure alone.",
    },
    Recipe {
        name: "writing-review",
        summary: "Review facts, numbers, argument, style and format, then revise (3 rounds)",
        kind: Kind::Document,
        web: true,
        template: "Review {target} and revise it until it is ready to publish. Cover all five \
lenses: sources and quoted data, numbers, argument, style and register, and format and \
structure. The work is done when every claim has a verdict, no blocker or major finding is \
open, and the checks the repo has for this document pass.",
    },
    Recipe {
        name: "research",
        summary: "Research a question and write a report where every claim has a checked source",
        kind: Kind::Document,
        web: true,
        template: "Research this and write a report: {target}. Put the report where the repo keeps \
such documents, or in docs/research/ when it has no such place. Answer the question directly, \
give the evidence for and against, and say what stays unknown. The work is done when every \
claim in the report has a source that a second worker reopened, and no blocker or major \
finding is open.",
    },
    Recipe {
        name: "design-review",
        summary: "Check a design against the code and specs it relies on, then revise (3 rounds)",
        kind: Kind::Document,
        web: false,
        template: "Review the design in {target} and revise it into a final design. Treat every \
statement about what the code, a contract, a spec or another document does or says as a claim, \
and check it against that file at this commit. Review it for correctness against the code and \
specs, security and failure modes, cost and operations, missing cases, and clarity. Do not \
change code. The work is done when every claim has a verdict, no blocker or major finding is \
open, and every decision that belongs to the owner is listed with its options.",
    },
    Recipe {
        name: "10x",
        kind: Kind::Code,
        web: false,
        summary: "Make it 10x faster: measure, then redesign for IO, memory and CPU",
        template: "Make {target} 10x faster. Measure first: write or find a benchmark that reflects \
real use and record the baseline. Then measure and redesign for optimal IO, memory and CPU \
use. Keep every existing test passing. Report before and after numbers from the same benchmark.",
    },
    Recipe {
        name: "difftest",
        kind: Kind::Code,
        web: false,
        summary: "Differentially test against a reference and close all gaps",
        template: "Differentially test {target} and close all gaps. Build a harness that feeds the \
same generated inputs to both sides and compares outputs. Fix every difference in our code \
(not in the reference), and keep the harness in the repo so it can run again.",
    },
    Recipe {
        name: "state-machines",
        kind: Kind::Code,
        web: false,
        summary: "Encode implicit state machines in the type system",
        template: "Find all implicit state machines in {target}, encode all correct states in the \
type system, and eliminate bug categories at compile time. Invalid transitions must not compile.",
    },
    Recipe {
        name: "lock-free",
        kind: Kind::Code,
        web: false,
        summary: "Replace shared mutable state with lock-free or actor designs",
        template: "Find shared state patterns in {target} and replace them with lock-free \
alternatives using the actor pattern. Measure contention before and after.",
    },
    Recipe {
        name: "join",
        kind: Kind::Code,
        web: false,
        summary: "Run independent sequential async calls concurrently",
        template: "Find all sequential async calls in {target} that do not depend on each other and \
run them concurrently (for example tokio::join! or Promise.all). Keep error handling the same.",
    },
    Recipe {
        name: "otel",
        kind: Kind::Code,
        web: false,
        summary: "Add OpenTelemetry and measure bottlenecks end to end",
        template: "Add OpenTelemetry observability to {target} and measure all bottlenecks end to \
end by component. Report the top bottlenecks with numbers.",
    },
    Recipe {
        name: "tigerstyle",
        kind: Kind::Code,
        web: false,
        summary: "Reimplement with TigerStyle (assertions, explicit limits, simple control flow)",
        template: "Using TigerStyle, reimplement {target}: assertions on every invariant, explicit \
upper bounds on loops and queues, static allocation where possible, and simple control flow. \
Keep the public behavior the same and prove it with tests.",
    },
    Recipe {
        name: "dst",
        kind: Kind::Code,
        web: false,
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
