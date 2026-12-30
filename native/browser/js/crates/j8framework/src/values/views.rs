//! Where the elements of typed arrays are, for machine code to reach them without a look at the objects.

use core::cell::Cell;

use crate::{BufferData, ElementKind, JsObject, ObjectKind, Scope};

std::thread_local! {
    /// Changes whenever objects of this thread or the bytes of one of its buffers may have moved or gone.
    static MOVES: Cell<u64> = const { Cell::new(1) };
}

/// Objects may have moved or gone.
pub(crate) fn moved() {
    bytes_moved();
    super::changed();
    super::globals_changed();
}

/// The bytes of a buffer may have moved or gone.
pub(crate) fn bytes_moved() {
    super::places::renumber(&MOVES);
}

/// The elements of the typed array at `object`, as long as `moves` is [`Views::moves`].
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct View {
    object: usize,
    bytes: usize,
    length: usize,
    moves: u64,
    kind: u64,
    /// The prototype that the array had when its `length` was found to be the getter for that, two prototypes above it. It still is if this is still the
    /// prototype, the array has no property of its own and `changes` is [`crate::Places::changes`].
    proto: usize,
    changes: u64,
    _spare: [u64; 1],
}

/// The arrays used last, by address.
pub struct Views([Cell<View>; Self::SIZE]);

impl Default for Views {
    fn default() -> Self {
        Self([const { Cell::new(View { object: 0, bytes: 0, length: 0, moves: 0, kind: 0, proto: 0, changes: 0, _spare: [0; 1] }) }; Self::SIZE])
    }
}

impl Views {
    /// Two arrays of one loop at the same place take turns there, and each element of either costs a whole step. With 32 places that happened to
    /// every other loop over six arrays. A game with some thousand arrays in use for each picture had to have a quarter of them looked up again with 1,024.
    pub const SIZE: usize = 1 << 12;
    pub const VIEW: usize = size_of::<View>();
    pub const OBJECT: usize = core::mem::offset_of!(View, object);
    pub const BYTES: usize = core::mem::offset_of!(View, bytes);
    pub const LENGTH: usize = core::mem::offset_of!(View, length);
    pub const MOVES: usize = core::mem::offset_of!(View, moves);
    pub const KIND: usize = core::mem::offset_of!(View, kind);
    pub const PROTO: usize = core::mem::offset_of!(View, proto);
    pub const CHANGES: usize = core::mem::offset_of!(View, changes);
    /// The view of an object is at its address shifted right by the one, exclusive or by the other.
    pub const SHIFTS: [u32; 2] = [4, 9];

    /// An array whose place another one takes goes to the place with this bit of the number changed, so that two of one loop do not take turns.
    /// That is far away: arrays that were made one after the other, as those of a loop often are, have places near each other.
    pub const SECOND: usize = Self::SIZE / 2;

    /// The number to compare that of a view with, on this thread and as long as it runs.
    pub fn moves() -> *const u64 {
        MOVES.with(Cell::as_ptr)
    }

    /// Keeps where the elements of `o` are, if they are numbers in memory that only this thread uses, and gives the address of that view.
    /// `plain`: whether `o` has no property of its own, and its `length` is that of all typed arrays, two prototypes above it.
    pub fn keep(&self, o: JsObject<'_>, plain: bool) -> Option<*const ()> {
        let (kind, view) = Scope::typed_array(o)?;
        let buffer = view.buffer.borrow();
        let ObjectKind::ArrayBuffer(data) = &buffer.kind else { return None };
        let (bytes, length) = Self::elements(data, kind, view.offset, view.length)?;
        let object = o.as_ptr().addr();
        let at = Self::place(object);
        let [place, second_place] = [at, at ^ Self::SECOND].map(|at| &self.0[at]);
        let olds = [place, second_place].map(Cell::get);
        let mut view = View { object, bytes, length, moves: MOVES.get(), kind: kind as u64, ..View::default() };
        if plain
            && let Some(first) = o.get().proto()
            && let Some(second) = first.get().proto()
        {
            first.get().watch();
            second.get().watch();
            // SAFETY: the number is of this thread, for as long as that runs.
            (view.proto, view.changes) = (first.as_ptr().addr(), unsafe { *crate::Places::changes() });
        } else if !plain && let Some(old) = olds.iter().find(|old| old.object == object) {
            (view.proto, view.changes) = (old.proto, old.changes);
        }
        // One that is here only as another took its own place would push out the one it made room for, and so on.
        if olds[0].object != object && olds[0].moves == view.moves && Self::place(olds[0].object) == at {
            second_place.set(olds[0]);
        }
        place.set(view);
        Some(core::ptr::from_ref(place).cast())
    }

    fn place(object: usize) -> usize {
        let [first, second] = Self::SHIFTS;
        ((object >> first) ^ (object >> second)) % Self::SIZE
    }

    fn elements(data: &BufferData, kind: ElementKind, offset: usize, length: Option<usize>) -> Option<(usize, usize)> {
        if data.shared || data.is_immutable() {
            return None;
        }
        let bytes = data.bytes()?.get(offset..)?;
        let room = bytes.len() / kind.size();
        let length = length.unwrap_or(room);
        (length <= room).then(|| (bytes.as_ptr().expose_provenance(), length))
    }
}
