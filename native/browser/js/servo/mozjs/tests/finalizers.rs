/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! A finalizer can ask whether the heap is busy, whoever began the collection.

use std::cell::Cell;
use std::ptr;

use mozjs::jsapi::JS::{HeapState, RuntimeHeapState};
use mozjs::jsapi::{
    GCContext, JSClass, JSClassOps, JSObject, OnNewGlobalHookOption, JSCLASS_FOREGROUND_FINALIZE,
};
use mozjs::jsval::UndefinedValue;
use mozjs::realm::AutoRealm;
use mozjs::rooted;
use mozjs::rust::wrappers2::{JS_NewGlobalObject, JS_NewObject, JS_GC};
use mozjs::rust::{evaluate_script, CompileOptionsWrapper};
use mozjs::rust::{JSEngine, RealmOptions, Runtime, SIMPLE_GLOBAL_CLASS};

thread_local! {
    /// How many finalizers found the heap busy, and idle.
    static FOUND: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

fn is_idle() -> bool {
    matches!(unsafe { RuntimeHeapState() }, HeapState::Idle)
}

unsafe extern "C" fn finalize(_: *mut GCContext, _: *mut JSObject) {
    let (busy, idle) = FOUND.get();
    FOUND.set(if is_idle() { (busy, idle + 1) } else { (busy + 1, idle) });
}

static CLASS_OPS: JSClassOps = JSClassOps {
    addProperty: None,
    delProperty: None,
    enumerate: None,
    newEnumerate: None,
    resolve: None,
    mayResolve: None,
    finalize: Some(finalize),
    call: None,
    construct: None,
    trace: None,
};

static CLASS: JSClass = JSClass {
    name: c"Counted".as_ptr(),
    flags: JSCLASS_FOREGROUND_FINALIZE,
    cOps: &CLASS_OPS as *const JSClassOps,
    spec: ptr::null(),
    ext: ptr::null(),
    oOps: ptr::null(),
};

#[test]
fn finalizers_find_the_heap_busy() {
    const OBJECTS: usize = 1000;
    let engine = JSEngine::init().unwrap();
    let mut runtime = Runtime::new(engine.handle());
    let context = runtime.cx();
    unsafe {
        rooted!(&in(context) let global = JS_NewGlobalObject(
            context,
            &SIMPLE_GLOBAL_CLASS,
            ptr::null_mut(),
            OnNewGlobalHookOption::FireOnNewGlobalHook,
            &*RealmOptions::default(),
        ));
        let make = |context: &mut _| {
            for _ in 0..OBJECTS {
                JS_NewObject(context, &CLASS);
            }
        };
        make(&mut AutoRealm::new_from_handle(context, global.handle()));

        // The script makes so much that the engine collects by itself.
        rooted!(&in(context) let mut rval = UndefinedValue());
        let options = CompileOptionsWrapper::new(&context, c"test".to_owned(), 1);
        let script = "let last; for (let i = 0; i < 3e6; i++) last = { i, before: [i] }; last.i";
        evaluate_script(context, global.handle(), script, rval.handle_mut(), options).unwrap();
        let (busy, idle) = FOUND.get();
        assert!(busy > 0, "the script did not collect");
        assert_eq!(idle, 0);
        assert!(is_idle());

        make(&mut AutoRealm::new_from_handle(context, global.handle()));
        JS_GC(context, mozjs::jsapi::JS::GCReason::API);
    }
    let (busy, idle) = FOUND.get();
    assert!(busy > OBJECTS, "{busy} finalizers ran");
    assert_eq!(idle, 0);
    assert!(is_idle());
}
