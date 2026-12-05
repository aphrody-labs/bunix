#include "root.h"
#include "ZigGlobalObject.h"

#include <JavaScriptCore/ArrayBuffer.h>
#include <JavaScriptCore/JSArrayBuffer.h>

// The memory belongs to wgpu-core until `unmap`; `release` drops the Rust reference that keeps the buffer alive.
extern "C" JSC::EncodedJSValue Bun__WebGPU__externalArrayBuffer(JSC::JSGlobalObject* globalObject, uint8_t* data, size_t length, void* context, void (*release)(void*))
{
    auto& vm = JSC::getVM(globalObject);
    auto buffer = JSC::ArrayBuffer::createFromBytes(std::span<const uint8_t> { data, length }, createSharedTask<void(void*)>([context, release](void*) {
        release(context);
    }));
    return JSC::JSValue::encode(JSC::JSArrayBuffer::create(vm, globalObject->arrayBufferStructure(), WTF::move(buffer)));
}

extern "C" void Bun__WebGPU__detachArrayBuffer(JSC::EncodedJSValue value)
{
    auto* arrayBuffer = JSC::jsDynamicCast<JSC::JSArrayBuffer*>(JSC::JSValue::decode(value));
    if (!arrayBuffer || arrayBuffer->impl()->isDetached())
        return;
    arrayBuffer->impl()->detach(arrayBuffer->vm());
}
