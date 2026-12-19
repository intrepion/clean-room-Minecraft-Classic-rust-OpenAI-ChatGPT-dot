#include <jni.h>
#include "ochre_mobile.h"

#define JNI_METHOD(name) Java_com_intrepion_ochrereach_Native_##name

_Static_assert(sizeof(uintptr_t) <= sizeof(jlong),
               "A JNI long must hold a native pointer");

static OchreGame *game(jlong handle) {
    return (OchreGame *)(uintptr_t)handle;
}

JNIEXPORT jlong JNICALL JNI_METHOD(create)(JNIEnv *env, jobject self, jint seed) {
    (void)env;
    (void)self;
    return (jlong)(uintptr_t)ochre_game_create((uint32_t)seed);
}

JNIEXPORT jlong JNICALL JNI_METHOD(load)(JNIEnv *env, jobject self, jbyteArray bytes) {
    (void)self;
    if (!bytes) return 0;
    const size_t length = (size_t)(*env)->GetArrayLength(env, bytes);
    if (length != ochre_game_save_size()) return 0;
    jbyte *data = (*env)->GetByteArrayElements(env, bytes, NULL);
    if (!data) return 0;
    OchreGame *loaded = ochre_game_load((const uint8_t *)data, length);
    (*env)->ReleaseByteArrayElements(env, bytes, data, JNI_ABORT);
    return (jlong)(uintptr_t)loaded;
}

JNIEXPORT void JNICALL JNI_METHOD(destroy)(JNIEnv *env, jobject self, jlong handle) {
    (void)env;
    (void)self;
    ochre_game_destroy(game(handle));
}

JNIEXPORT void JNICALL JNI_METHOD(tick)(JNIEnv *env, jobject self, jlong handle,
                                       jint lateral, jint forward, jboolean jump) {
    (void)env;
    (void)self;
    ochre_game_tick(game(handle), lateral, forward, jump == JNI_TRUE);
}

JNIEXPORT void JNICALL JNI_METHOD(look)(JNIEnv *env, jobject self, jlong handle,
                                       jint dx, jint dy) {
    (void)env;
    (void)self;
    ochre_game_look(game(handle), dx, dy);
}

JNIEXPORT jboolean JNICALL JNI_METHOD(edit)(JNIEnv *env, jobject self, jlong handle,
                                           jint code) {
    (void)env;
    (void)self;
    if (code < 0 || code > OCHRE_PLACE_TEAL) return JNI_FALSE;
    return ochre_game_edit(game(handle), (uint8_t)code) ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT jint JNICALL JNI_METHOD(saveSize)(JNIEnv *env, jobject self) {
    (void)env;
    (void)self;
    return (jint)ochre_game_save_size();
}

JNIEXPORT jboolean JNICALL JNI_METHOD(save)(JNIEnv *env, jobject self, jlong handle,
                                           jbyteArray bytes) {
    (void)self;
    if (!bytes) return JNI_FALSE;
    const size_t length = (size_t)(*env)->GetArrayLength(env, bytes);
    if (length != ochre_game_save_size()) return JNI_FALSE;
    jbyte *data = (*env)->GetByteArrayElements(env, bytes, NULL);
    if (!data) return JNI_FALSE;
    const bool written = ochre_game_save(game(handle), (uint8_t *)data, length);
    (*env)->ReleaseByteArrayElements(env, bytes, data, written ? 0 : JNI_ABORT);
    return written ? JNI_TRUE : JNI_FALSE;
}
