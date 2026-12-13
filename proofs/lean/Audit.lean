-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Lean
import Jlreq

/-!
# The axiom audit

`lake exe jlreq-audit [LIBRARY]` imports the library `LIBRARY`, `Jlreq` unless another is named, and reads every declaration its modules make out of the imported environment.
It prints one line for each theorem the library exports, sorted by name, of four columns separated by tabs:
the theorem;
the axioms it rests on, joined by commas;
its type as the kernel holds it, printed under `pp.all` on one line;
and its witnesses, joined by commas.
A theorem is exported when it is public and written in a source, which leaves out private lemmas and witnesses, and every theorem the elaborator derives: an equation lemma, and the injectivity and size theorems of a constructor.

The type is printed with every implicit argument, instance, universe and proof shown, every constant named in full, and no notation, so it says what the theorem states whatever the source's notation and instances made of the text the source wrote.
`xtask lean` holds it to the `type` its entry in `THEOREMS.toml` freezes, which is how a notation or an instance that changed what a frozen statement means, while leaving its text alone, is found.

A witness of a theorem is a private theorem of the library whose proof is that theorem applied to as many arguments as it takes before its conclusion, so the arguments are an input its hypotheses hold of together, and the kernel has checked that they do.
`xtask lean` requires the witness each entry names to be one this column lists.
A witness discharges only the hypotheses the theorem opens with, so every hypothesis of an exported theorem is one of those leading binders.
The audit rejects an exported theorem whose conclusion holds a hypothesis of its own: a `∀` or an arrow, anywhere in the conclusion, that binds a proof of a proposition, as `P v ∧ (H v → Q v)` does, where nothing shows that `H v` can hold and the second half may be vacuous.
It reads the conclusion as the kernel holds it and unfolds no definition, so `¬ P`, a claim that `P` never holds, is not one.

Every declaration the library makes, exported or not, is held to the axioms `allowed` names, and each one outside them is reported on standard error with a reason, as is an exported theorem with a hypothesis inside its conclusion:
`sorryAx` is an unfinished proof, the axioms Lean declares under its own namespace and one `native_decide` or `bv_decide` generates trust compiled code, and anything else is an axiom a source declared.
The check is an allowlist, because `native_decide` now leaves an axiom of its own name in each proof that uses it rather than one shared name a denylist could hold.

It exits 0 when every declaration is within the allowlist, 1 when one is not, and 2 when it could not run: a usage error, a library that cannot be imported, or one that exports no theorem, since an empty report must not read as a clean one.

The static `import Jlreq` above makes Lake build the library before this executable.
The audit itself reads the `.olean` files through `Lean.importModules`, without their environment extensions, so `Lean.collectAxioms` walks every proof term down to its axioms rather than reading what the compiler recorded.
Another library is audited from the files its own build left, which is how `just lean-selftest` holds this program to rejecting the canary in `proofs/lean-canary`.
-/

open Lean

namespace JlreqAudit

/-- The axioms a declaration may rest on: Lean's three standard ones, and nothing else. -/
def allowed : Array Name :=
  #[``propext, ``Classical.choice, ``Quot.sound]

/-- The library audited when the command line names none. -/
def defaultLibrary : Name :=
  `Jlreq

/-- The options a type is printed under: `pp.all`, and no bound on the steps the printer takes, so no part of a type is elided as `⋯`. -/
def printing : Options :=
  pp.maxSteps.set (pp.all.set {} true) 1000000000

/-- Run `action` over the environment `env`, under the options a type is printed under. -/
def inEnvironment {α : Type} (env : Environment) (action : CoreM α) : IO α :=
  action.toIO' { fileName := "jlreq-audit", fileMap := default, options := printing } { env }

/-- The module that declares `name`, when an imported module does. -/
def moduleOf (env : Environment) (name : Name) : Option Name :=
  (env.getModuleIdxFor? name).bind fun index => env.header.moduleNames[index.toNat]?

/-- Whether a declaration's module is `library`'s root or a module under it. -/
def inLibrary (env : Environment) (library name : Name) : Bool :=
  (moduleOf env name).any library.isPrefixOf

/-- Whether a source wrote `name`: the elaborator records where each declaration of a source stands, and records nothing for one it derives, such as an equation lemma or the injectivity theorem of a constructor. -/
def written (name : Name) : CoreM Bool :=
  return (← findDeclarationRangesCore? name).isSome

/-- Whether a theorem is one the library exports: public, and written in a source. -/
def exported (name : Name) : CoreM Bool :=
  return !isPrivateName name && !name.isInternalDetail && (← written name)

/-- Every declaration the library's modules make, sorted by name so the report is stable. -/
def declarations (env : Environment) (library : Name) : Array (Name × ConstantInfo) :=
  let found := env.constants.fold (init := #[]) fun found name info =>
    if inLibrary env library name then found.push (name, info) else found
  found.qsort fun a b => a.1.toString < b.1.toString

/-- Why an axiom outside the allowlist is there: the axioms under `Lean` are the ones that trust compiled code, and so is one `native_decide` generates. -/
def reason (found : Name) : String :=
  if found == ``sorryAx then "an unfinished proof"
  else if found.getRoot == `Lean then "trust in compiled code"
  else if found.components.any (·.toString.startsWith "_native") then "trust in compiled code"
  else "an axiom a source declares"

/-- The axioms of one declaration that the allowlist does not name, each with why it is there. -/
def rejections (axioms : Array Name) : Array String :=
  axioms.filter (!allowed.contains ·) |>.map fun found => s!"{found} ({reason found})"

/-- `text` on one line: every run of whitespace made one space, and none at either end. -/
def oneLine (text : String) : String :=
  let (words, last) := text.foldl (init := ((#[] : Array String), "")) fun (words, word) character =>
    if !character.isWhitespace then (words, word.push character)
    else if word.isEmpty then (words, word)
    else (words.push word, "")
  " ".intercalate (if last.isEmpty then words else words.push last).toList

/-- The type of a theorem as the report prints it: under `pp.all`, on one line. -/
def typeOf (info : ConstantInfo) : CoreM String := withCurrHeartbeats do
  let rendered ← (PrettyPrinter.ppExprWithInfos info.type).run'
  return oneLine (rendered.fmt.pretty 1000000000)

/-- Whether `e` binds a hypothesis: it is a `∀` or an arrow, and one of the binders it opens with is a proof of a proposition. -/
def bindsHypothesis (e : Expr) : MetaM Bool := do
  unless e.isForall do return false
  Meta.forallTelescope e fun binders _ => binders.anyM fun binder => do Meta.isProp (← Meta.inferType binder)

/-- Whether the conclusion of a theorem of type `type`, past the binders it opens with, binds a hypothesis anywhere inside it. -/
def nestedHypothesis (type : Expr) : MetaM Bool :=
  Meta.forallTelescope type fun _ conclusion => do
    let found ← IO.mkRef false
    Meta.forEachExpr' conclusion fun e => do
      if ← bindsHypothesis e then found.set true
      return true
    found.get

/-- Why the statement of an exported theorem is rejected, whatever its proof rests on. -/
def statementRejections (info : ConstantInfo) : CoreM (Array String) := withCurrHeartbeats do
  if ← (nestedHypothesis info.type).run' then
    return #["a hypothesis inside its conclusion (no witness shows it can hold)"]
  return #[]

/-- How many arguments a declaration of type `type` takes before its conclusion: the binders the type opens with. -/
def arity : Expr → Nat
  | .forallE _ _ body _ => arity body + 1
  | .mdata _ body => arity body
  | _ => 0

/-- The exported theorem the private theorem `info` witnesses: the one its proof applies to as many arguments as it takes. -/
def witnessed (env : Environment) (library : Name) (info : ConstantInfo) : Option Name := do
  guard info.isTheorem
  let proof := (← info.value? (allowOpaque := true)).consumeMData
  let .const head _ := proof.getAppFn | none
  let target ← env.find? head
  guard (target.isTheorem && inLibrary env library head && proof.getAppNumArgs == arity target.type)
  return head

/-- Every witness among `all` of each theorem, by the theorem's name, each under the name its source gave it. -/
def witnesses (env : Environment) (library : Name) (all : Array (Name × ConstantInfo)) : CoreM (Std.HashMap Name (Array Name)) := do
  let mut found : Std.HashMap Name (Array Name) := {}
  for (name, info) in all do
    if isPrivateName name && (← written name) then
      if let some target := witnessed env library info then
        found := found.insert target ((found.getD target #[]).push (privateToUserName name))
  return found

/-- The one line the report prints for an exported theorem. -/
def line (name : Name) (info : ConstantInfo) (witnesses axioms : Array Name) : CoreM String := do
  let axioms := ",".intercalate (axioms.map toString).toList
  let named := ",".intercalate (witnesses.map toString).toList
  return s!"{name}\t{axioms}\t{← typeOf info}\t{named}"

/-- The library the command line names, or `none` when it names more than one or an empty one. -/
def library : List String → Option Name
  | [] => some defaultLibrary
  | [given] => if given.toName.isAnonymous then none else some given.toName
  | _ => none

/-- Import `library` from the built `.olean` files on the search path. -/
def load (library : Name) : IO Environment := do
  initSearchPath (← findSysroot)
  importModules #[{ module := library }] {}

/-- Report every declaration of `library` in the environment, and answer the exit code. -/
def audit (library : Name) : CoreM UInt32 := do
  let env ← getEnv
  let all := declarations env library
  let theorems ← all.filterM fun (name, info) => return info.isTheorem && (← exported name)
  if theorems.isEmpty then
    IO.eprintln s!"jlreq-audit: {library} exports no theorem"
    return 2
  let found ← witnesses env library all
  let mut rejected := 0
  for (name, info) in all do
    let axioms ← withCurrHeartbeats (collectAxioms name)
    let listed := theorems.any (·.1 == name)
    if listed then
      IO.println (← line name info (found.getD name #[]) axioms)
    let mut reasons := rejections axioms
    if listed then
      reasons := reasons ++ (← statementRejections info)
    unless reasons.isEmpty do
      rejected := rejected + 1
      IO.eprintln s!"jlreq-audit: REJECT {name}: {", ".intercalate reasons.toList}"
  IO.eprintln s!"jlreq-audit: {theorems.size} exported theorem(s) and {all.size} declaration(s) of {library} read, {rejected} rejected"
  return if rejected == 0 then 0 else 1

end JlreqAudit

open JlreqAudit in
/-- Audit the library the command line names; the module documentation gives the exit codes. -/
def main (arguments : List String) : IO UInt32 := do
  let some chosen := library arguments
    | IO.eprintln "usage: jlreq-audit [LIBRARY]"
      return 2
  let env ← try load chosen
    catch error =>
      IO.eprintln s!"jlreq-audit: cannot import {chosen}; build it first: {error}"
      return 2
  inEnvironment env (audit chosen)
