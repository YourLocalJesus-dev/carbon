//! Functions of a script in place of native ones that call another for each element, as `map` and `sort` do.
//!
//! A native function would enter the machine code of its callback anew for each element. These are machine code themselves, which calls the callback as any
//! other function. A page cannot tell them apart from the native ones: they are never handed out and leave no trace in the stacks of errors.

use j8bytecode::{Insn, Op, Unit as CodeUnit};
use j8compiler::Compile;
use j8framework::{Error, Scope, Twin, Value};

use crate::Executor;

/// What a [`Twin`] is called with: the function itself and its arguments.
pub(crate) type TwinCall<'scope> = (Value<'scope>, [Value<'scope>; Twin::ARGUMENTS]);

impl Executor<'_> {
    const TWINS: &'static str = include_str!("twins.js");

    /// The twins whose first write to an element makes a new one, as an array literal does. An assignment would ask what lists inherit from, and give a
    /// setter there the list that nobody is to see yet.
    const DEFINES: [&'static str; 3] = ["map", "filter", "sort"];

    /// The twin to call instead of the native function that has `twin`, with its arguments, if it can do the same. Runs no script and does not collect.
    #[inline]
    pub(crate) fn twin_for<'scope>(&self, a: &mut Scope<'scope, '_>, twin: &Twin, this: Value<'scope>, args: &[Value<'scope>]) -> Option<TwinCall<'scope>> {
        let twins = (*a.context.twins.get())?;
        self.may_be_twin(a, args)?;
        let function = twins.elements().get(twin.which.into())?;
        Some((function, (twin.ready)(a, this, args)?))
    }

    /// Whether [`Self::twin_for`] may give one that has no machine code yet.
    #[inline]
    pub(crate) fn interprets_twin<'scope>(&self, a: &Scope<'scope, '_>, twin: &Twin, args: &[Value<'scope>]) -> bool {
        let function = (*a.context.twins.get()).and_then(|twins| twins.elements().get(twin.which.into())).and_then(|f| f.as_object());
        function.and_then(|f| f.closure()).is_some_and(|f| self.code(&f).prepared.get().is_none_or(|p| !p.heat.is_made())) && self.may_be_twin(a, args).is_some()
    }

    /// Whether the callback is one that a twin could call, and nobody watches. Only one with machine code: the native functions call the others with less
    /// around it, and while a page loads most run a few times.
    #[inline]
    fn may_be_twin<'scope>(&self, a: &Scope<'scope, '_>, args: &[Value<'scope>]) -> Option<()> {
        let closure = args.first()?.as_object()?.closure()?;
        let code = self.code(&closure);
        let is_made = code.prepared.get().is_some_and(|p| p.heat.is_made());
        (is_made && self.tier.is_none() && self.debug.is_none() && !a.profiler.is_enabled() && !code.class_constructor).then_some(())
    }

    /// Makes the twins of this realm if a callback is there that has machine code: the native functions are as good for others.
    #[inline]
    pub(crate) fn want_twins<'scope>(&self, a: &mut Scope<'scope, '_>, args: &[Value<'scope>]) {
        if a.context.twins.get().is_none() && self.wasm_tier.is_some() && self.may_be_twin(a, args).is_some() {
            // If it fails, as the execution is to end, there are none.
            _ = self.make_twins(a);
        }
    }

    #[cold]
    #[inline(never)]
    fn make_twins(&self, a: &mut Scope<'_, '_>) -> Result<(), Error> {
        let source = j8framework::Source { text: Self::TWINS, file: "" };
        let mut unit = CodeUnit::compile_eval(&source, j8framework::CodeKind::Script, false, self.debug_info())?;
        for f in unit.functions.iter_mut().filter(|f| Self::DEFINES.contains(&&*f.name)) {
            let write = alloc::sync::Arc::get_mut(&mut f.code).and_then(|code| code.insns.iter_mut().find(|w| w.op() == Some(Op::SetKeyed)));
            let write = write.expect("each of them has one");
            *write = Insn::dab(Op::SetInArrayLiteral, write.d(), write.a(), write.b());
        }
        let main = self.load_script(a.mc, unit, source.file, source.text.into());
        let level = self.deeper(a)?;
        let twins = self.deep(level, || self.run_script(a, main))?;
        let twins = twins.as_object();
        if let Some(twins) = twins {
            for closure in twins.elements().iter().filter_map(|twin| twin.as_object()?.closure()) {
                self.code(&closure).twin.set(true);
            }
        }
        a.context.twins.set(a.mc, twins);
        Ok(())
    }
}
