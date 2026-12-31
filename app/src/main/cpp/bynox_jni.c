#include <jni.h>
#include <stdlib.h>

extern char* bynox_handle_command_json(const char* cmd_ptr);
extern void bynox_free_string(char* ptr);

JNIEXPORT jstring JNICALL
Java_com_badmanlabs_bynox_BynoxNative_nativeHandleCommandJson(
    JNIEnv* env,
    jobject thiz,
    jstring command_json
) {
    (void)thiz;
    if (command_json == NULL) {
        return (*env)->NewStringUTF(
            env,
            "{\"ok\":false,\"code\":\"INVALID_INPUT\",\"message\":\"null command\"}"
        );
    }
    const char* raw_cmd = (*env)->GetStringUTFChars(env, command_json, NULL);
    if (raw_cmd == NULL) {
        return (*env)->NewStringUTF(
            env,
            "{\"ok\":false,\"code\":\"INTERNAL\",\"message\":\"failed to read UTF-8 command\"}"
        );
    }
    char* rust_resp = bynox_handle_command_json(raw_cmd);
    (*env)->ReleaseStringUTFChars(env, command_json, raw_cmd);

    if (rust_resp == NULL) {
        return (*env)->NewStringUTF(
            env,
            "{\"ok\":false,\"code\":\"INTERNAL\",\"message\":\"null response from rust core\"}"
        );
    }
    jstring result = (*env)->NewStringUTF(env, rust_resp);
    bynox_free_string(rust_resp);
    return result;
}
