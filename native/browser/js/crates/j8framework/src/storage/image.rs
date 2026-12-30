//! Objects as they are when they were just made, for machine code to make more of them.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::mem::MaybeUninit;

use paragc::Tlab;

use crate::{JsEnv, JsObject, Layout, Scope, ScopeLocal, Trace, Value, ValueCell};

/// What an [`Image`] is of: one object, and maybe another that only it refers to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ImageKind {
    /// Nothing is known.
    #[default]
    None,
    /// An object by itself.
    Single,
    /// An object with more properties than are in it.
    Store,
    /// An array with elements.
    Elements,
    /// A function, and where it says what it runs and in which context.
    Function,
    /// A context, which has another above it.
    Context,
    /// As the last two, but outside of all contexts.
    OuterFunction,
    OuterContext,
    /// Nothing: it is a constructor whose parent makes the object.
    Above,
}

/// How an [`Image`] is made up: machine code is only good for others of the same form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Form {
    pub kind: ImageKind,
    /// How many words each of the two objects has.
    pub first: u16,
    pub second: u16,
    /// Of what `new` makes: another constructor runs than the one it is for.
    pub through: bool,
}

impl Form {
    /// The most words of an image.
    const MOST: usize = 96;

    pub const fn number(self) -> u64 {
        (self.through as u64) << 40 | (self.kind as u64) << 32 | (self.first as u64) << 16 | self.second as u64
    }

    /// The words of both objects.
    pub const fn words(self) -> usize {
        self.first as usize + self.second as usize
    }

    /// Where the first object refers to the second one, in bytes: there the image has the distance from its start.
    pub const fn link(self) -> Option<usize> {
        match self.kind {
            ImageKind::Store => Some(Layout::ROOM_HEADER + Layout::OBJECT_STORE),
            ImageKind::Elements => Some(Layout::ROOM_HEADER + Layout::ARRAY_ROOT),
            ImageKind::Function | ImageKind::OuterFunction => Some(Layout::ROOM_HEADER + Layout::OBJECT_CALL),
            ImageKind::None | ImageKind::Above | ImageKind::Single | ImageKind::Context | ImageKind::OuterContext => None,
        }
    }

    /// Whether there was no context that the object could be made in.
    pub const fn is_outer(self) -> bool {
        matches!(self.kind, ImageKind::OuterFunction | ImageKind::OuterContext)
    }

    /// Where the address of the context goes that the object is made in, in bytes.
    pub const fn context(self) -> Option<usize> {
        match self.kind {
            ImageKind::Function => Some(self.first as usize * 8 + Layout::ROOM_HEADER + Layout::FAST_CLOSURE + Layout::CLOSURE_ENV),
            ImageKind::Context => Some(Layout::ROOM_HEADER + Layout::ENV_PARENT),
            _ => None,
        }
    }
}

/// The memory of what an instruction made the last time, before anything was done with it. It says where other objects are, but keeps none of them
/// alive, so it is only good until the next collection, and only in the realm it was made in.
#[repr(C)]
pub struct Image {
    /// See [`crate::Mutation::generation`].
    generation: Cell<u64>,
    realm: Cell<usize>,
    form: Cell<u64>,
    words: Cell<*const MaybeUninit<u64>>,
    /// What `words` is in, and how the image is made up.
    kept: RefCell<Box<[MaybeUninit<u64>]>>,
    parts: Cell<Form>,
    /// Of what `new` makes: the constructor and `new.target`, as values; where the latter has its `prototype`, and what was there. Both are in objects that stay
    /// where they are until the next collection.
    class: Cell<u64>,
    target: Cell<u64>,
    prototype_at: Cell<usize>,
    prototype: Cell<u64>,
    /// Where the constructor has its parent, what was there, and the parent as a value, if that is the one to call.
    parent_at: Cell<usize>,
    parent: Cell<u64>,
    maker: Cell<u64>,
    /// How many other constructors there were since then.
    others: Cell<u8>,
}

impl Default for Image {
    fn default() -> Self {
        Self { generation: Cell::new(Self::NEVER), realm: Cell::new(0), form: Cell::new(0), words: Cell::new(core::ptr::null()), kept: RefCell::default(), parts: Cell::default(), class: Cell::new(0), target: Cell::new(0), prototype_at: Cell::new(0), prototype: Cell::new(0), parent_at: Cell::new(0), parent: Cell::new(0), maker: Cell::new(0), others: Cell::new(0) }
    }
}

impl Image {
    pub const GENERATION: usize = core::mem::offset_of!(Self, generation);
    pub const REALM: usize = core::mem::offset_of!(Self, realm);
    pub const FORM: usize = core::mem::offset_of!(Self, form);
    pub const WORDS: usize = core::mem::offset_of!(Self, words);
    pub const CLASS: usize = core::mem::offset_of!(Self, class);
    pub const TARGET: usize = core::mem::offset_of!(Self, target);
    pub const PROTOTYPE_AT: usize = core::mem::offset_of!(Self, prototype_at);
    pub const PROTOTYPE: usize = core::mem::offset_of!(Self, prototype);
    pub const PARENT_AT: usize = core::mem::offset_of!(Self, parent_at);
    pub const PARENT: usize = core::mem::offset_of!(Self, parent);
    pub const MAKER: usize = core::mem::offset_of!(Self, maker);

    /// Nothing was made yet, or only once: most of what makes something does that only once.
    const NEVER: u64 = u64::MAX;
    const ONCE: u64 = u64::MAX - 1;

    /// What stands for the realm: where that has the prototype of strings, which machine code knows.
    fn realm(a: &Scope<'_, '_>) -> usize {
        core::ptr::from_ref(&a.context.string_proto).addr()
    }

    pub fn form(&self) -> Form {
        self.parts.get()
    }

    /// `v` was just made, in `context` if that is given, and nothing else was done to it.
    #[inline]
    pub fn note<'scope>(&self, a: &Scope<'scope, '_>, v: Value<'scope>, context: Option<JsEnv<'scope>>) {
        if Layout::PLAIN_WRITES && (self.generation.get() != a.mc.generation() || self.realm.get() != Self::realm(a)) {
            self.take(a, v, context);
        }
    }

    /// `o` was just made for the constructor `class`, which runs next, and `target`, and nothing else was done to it. None if a parent of `class` makes it.
    /// `maker` is the one that runs, `class` itself or one that it hands all its work to.
    #[inline]
    pub fn note_new<'scope>(&self, a: &Scope<'scope, '_>, o: Option<Value<'scope>>, [class, target]: [Value<'scope>; 2], maker: Value<'scope>) {
        let same = self.class.get() == class.bits() && (o.is_none() || self.target.get() == target.bits());
        if Layout::PLAIN_WRITES && (self.generation.get() != a.mc.generation() || self.realm.get() != Self::realm(a) || !same) {
            self.take_new(a, o, class, target, maker);
        }
    }

    #[cold]
    fn take_new<'scope>(&self, a: &Scope<'scope, '_>, o: Option<Value<'scope>>, class: Value<'scope>, target: Value<'scope>, maker: Value<'scope>) {
        /// With more of them, there is none to wait for.
        const MOST: u8 = 8;
        if self.generation.get() == a.mc.generation() {
            // The object for another one is still good for that.
            if self.others.get() >= MOST {
                return;
            }
            self.others.set(self.others.get() + 1);
        } else {
            self.others.set(0);
        }
        self.class.set(0);
        let Some(o) = o else {
            if self.generation.get() == Self::NEVER {
                return self.generation.set(Self::ONCE);
            }
            self.keep(a, Form { kind: ImageKind::Above, ..Form::default() });
            if self.goes_through(class, maker) {
                self.class.set(class.bits());
            }
            return;
        };
        self.take(a, o, None);
        let prototype = || {
            let (o, props) = (o.as_object()?, target.as_object()?.get().props());
            let slot = props.position("prototype").filter(|&slot| slot < Layout::INLINE_PROPS && !props.is_dict())?;
            let there = props.read_data(slot).filter(|there| there.as_object().is_some_and(|there| o.get().proto().is_some_and(|proto| ScopeLocal::ptr_eq(proto, there))))?;
            Some((props.place(slot)?.expose_provenance(), there.bits()))
        };
        if self.form().kind != ImageKind::None
            && self.goes_through(class, maker)
            && let Some((at, there)) = prototype()
        {
            self.prototype_at.set(at);
            self.prototype.set(there);
            self.target.set(target.bits());
            self.class.set(class.bits());
        }
    }

    /// Notes who runs for `class`. False if that is not to be seen in one step.
    fn goes_through<'scope>(&self, class: Value<'scope>, maker: Value<'scope>) -> bool {
        let through = class.bits() != maker.bits();
        if through {
            let (Some(o), Some(parent)) = (class.as_object(), maker.as_object()) else { return false };
            if o.get().proto().is_none_or(|proto| !ScopeLocal::ptr_eq(proto, parent)) {
                return false;
            }
            let at = o.as_ptr().expose_provenance() + Layout::OBJECT_PROTO;
            self.parent_at.set(at);
            // SAFETY: the object's reference to its prototype is there, one word that only this thread writes.
            self.parent.set(unsafe { core::ptr::with_exposed_provenance::<u64>(at).read() });
            self.maker.set(maker.bits());
        }
        let form = Form { through, ..self.parts.get() };
        self.parts.set(form);
        self.form.set(form.number());
        true
    }

    #[cold]
    fn take<'scope>(&self, a: &Scope<'scope, '_>, v: Value<'scope>, context: Option<JsEnv<'scope>>) {
        if self.generation.get() == Self::NEVER {
            return self.generation.set(Self::ONCE);
        }
        let mut words = self.kept.borrow_mut();
        let mut made = core::mem::take(&mut *words).into_vec();
        made.clear();
        self.generation.set(Self::ONCE);
        let form = match v.as_context() {
            Some(env) => Self::of_context(env, context.is_none(), &mut made),
            None => v.as_object().and_then(|o| Self::of_object(o, context, &mut made)),
        };
        let Some(form) = form.filter(|form| form.words() == made.len() && made.len() <= Form::MOST) else { return self.parts.set(Form::default()) };
        *words = made.into_boxed_slice();
        self.words.set(words.as_ptr());
        self.keep(a, form);
    }

    /// It is one of that form from now on.
    fn keep(&self, a: &Scope<'_, '_>, form: Form) {
        self.parts.set(form);
        self.form.set(form.number());
        self.realm.set(Self::realm(a));
        self.generation.set(a.mc.generation());
    }

    /// Appends the memory of `x`, and says how many words that is.
    fn add<T: Trace>(x: ScopeLocal<'_, T>, to: &mut Vec<MaybeUninit<u64>>) -> Option<u16> {
        // SAFETY: it is an object of the heap, and was just made.
        let words = unsafe { Tlab::image(x.as_ptr().cast()) }?;
        to.extend_from_slice(words);
        u16::try_from(words.len()).ok()
    }

    fn of_object<'scope>(o: JsObject<'scope>, context: Option<JsEnv<'scope>>, to: &mut Vec<MaybeUninit<u64>>) -> Option<Form> {
        let d = o.get();
        // Another object that this one has would be that of all others too.
        if !d.is_bare() || d.props().is_dict() || (0..d.props().len()).any(|i| d.props().raw(i).is_none_or(|v| v.as_object().is_some() || v.as_accessor().is_some())) {
            return None;
        }
        let first = Self::add(o, to)?;
        let single = Form { kind: ImageKind::Single, first, second: 0, through: false };
        let (closure, store, elements) = (d.closure(), d.props().leaf()?, d.elements().leaf()?);
        let (form, from) = match (closure, store, elements) {
            (None, None, None) => return Some(single),
            (Some(c), None, None) if c.env.map(ScopeLocal::as_ptr) == context.map(ScopeLocal::as_ptr) => {
                let call = d.call_data()?;
                (Form { kind: if context.is_some() { ImageKind::Function } else { ImageKind::OuterFunction }, first, second: Self::add(call, to)?, through: false }, call.as_ptr().addr())
            }
            (None, Some(leaf), None) => (Form { kind: ImageKind::Store, first, second: Self::add(leaf, to)?, through: false }, leaf.as_ptr().addr()),
            (None, None, Some(leaf)) if d.elements().iter().all(|v| v.as_object().is_none()) => {
                (Form { kind: ImageKind::Elements, first, second: Self::add(leaf, to)?, through: false }, leaf.as_ptr().addr())
            }
            _ => return None,
        };
        let link = to.get_mut(form.link()? / 8)?;
        // SAFETY: a reference of the first object, which is all there.
        let word = unsafe { link.assume_init() };
        // What a reference has in its upper bits stays.
        *link = MaybeUninit::new(word.wrapping_sub(from as u64).wrapping_add((usize::from(first) * 8 + Layout::ROOM_HEADER) as u64));
        Some(form)
    }

    fn of_context<'scope>(env: JsEnv<'scope>, outer: bool, to: &mut Vec<MaybeUninit<u64>>) -> Option<Form> {
        let plain = env.get().is_inline() && env.get().extension.is_none() && env.get().values().iter().all(|v| v.as_object().is_none());
        if !plain {
            return None;
        }
        Some(Form { kind: if outer { ImageKind::OuterContext } else { ImageKind::Context }, first: Self::add(env, to)?, second: 0, through: false })
    }
}

const _: () = assert!(!crate::Layout::PLAIN_WRITES || size_of::<ValueCell<'static>>() == size_of::<u64>());
