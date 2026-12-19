/* Host EGL test of the exact Android shader files and Rust terrain. */
#include <EGL/egl.h>
#include <GLES3/gl3.h>
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include "ochre_mobile.h"

static GLuint shader(GLenum type, const char *path) {
    char source[4096];
    FILE *file = fopen(path, "rb");
    assert(file);
    size_t size = fread(source, 1, sizeof(source) - 1, file);
    assert(size > 0 && feof(file));
    fclose(file);
    source[size] = '\0';
    const char *text = source;
    GLuint name = glCreateShader(type);
    glShaderSource(name, 1, &text, NULL);
    glCompileShader(name);
    GLint ok;
    glGetShaderiv(name, GL_COMPILE_STATUS, &ok);
    if (!ok) {
        glGetShaderInfoLog(name, sizeof(source), NULL, source);
        fprintf(stderr, "%s: %s\n", path, source);
        exit(1);
    }
    return name;
}

static void frame(GLuint program, GLsizei vertices, int width, int height) {
    glViewport(0, 0, width, height);
    glUniform1f(glGetUniformLocation(program, "inverseAspect"), (float)height / width);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glDrawArrays(GL_TRIANGLES, 0, vertices);
    unsigned char *pixels = malloc((size_t)width * height * 4);
    assert(pixels);
    glReadPixels(0, 0, width, height, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
    assert(glGetError() == GL_NO_ERROR);
    size_t sky = 0, island = 0;
    for (int i = 0; i < width * height * 4; i += 4) {
        int distance = abs(pixels[i] - 133) + abs(pixels[i + 1] - 184) + abs(pixels[i + 2] - 186);
        if (distance <= 3) ++sky;
        if (distance >= 24) ++island;
    }
    free(pixels);
    assert(sky > (size_t)(width * height / 10));
    assert(island > (size_t)(width * height / 10));
    printf("%dx%d: %zu sky pixels, %zu terrain pixels\n", width, height, sky, island);
}

int main(int argc, char **argv) {
    assert(argc == 3);
    EGLDisplay display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    assert(display != EGL_NO_DISPLAY && eglInitialize(display, NULL, NULL));
    assert(eglBindAPI(EGL_OPENGL_ES_API));
    EGLint attributes[] = {
        EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
        EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_DEPTH_SIZE, 16, EGL_NONE,
    };
    EGLConfig config;
    EGLint count;
    assert(eglChooseConfig(display, attributes, &config, 1, &count) && count == 1);
    EGLint extent[] = { EGL_WIDTH, 320, EGL_HEIGHT, 320, EGL_NONE };
    EGLSurface surface = eglCreatePbufferSurface(display, config, extent);
    EGLint version[] = { EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE };
    EGLContext context = eglCreateContext(display, config, EGL_NO_CONTEXT, version);
    assert(surface != EGL_NO_SURFACE && context != EGL_NO_CONTEXT);
    assert(eglMakeCurrent(display, surface, surface, context));

    GLuint program = glCreateProgram();
    GLuint vertex = shader(GL_VERTEX_SHADER, argv[1]), fragment = shader(GL_FRAGMENT_SHADER, argv[2]);
    glAttachShader(program, vertex);
    glAttachShader(program, fragment);
    glLinkProgram(program);
    GLint linked;
    glGetProgramiv(program, GL_LINK_STATUS, &linked);
    assert(linked);
    glDeleteShader(vertex);
    glDeleteShader(fragment);
    glUseProgram(program);

    OchreGame *world = ochre_game_create(20261219);
    assert(world);
    const OchreCamera camera = ochre_game_camera(world);
    const OchreMesh mesh = ochre_game_mesh(world);
    assert(mesh.len > 0 && mesh.len % 18 == 0);
    GLuint buffer, vao;
    glGenVertexArrays(1, &vao);
    glBindVertexArray(vao);
    glGenBuffers(1, &buffer);
    glBindBuffer(GL_ARRAY_BUFFER, buffer);
    glBufferData(GL_ARRAY_BUFFER, (GLsizeiptr)(mesh.len * sizeof(float)), mesh.data, GL_STATIC_DRAW);
    ochre_game_destroy(world);
    for (GLuint i = 0; i < 2; ++i) {
        glEnableVertexAttribArray(i);
        glVertexAttribPointer(i, 3, GL_FLOAT, GL_FALSE, 24, (void *)(uintptr_t)(i * 12));
    }
    glUniform3f(glGetUniformLocation(program, "eye"), camera.x, camera.y, camera.z);
    glUniform3f(glGetUniformLocation(program, "direction"), camera.direction_x,
                camera.direction_y, camera.direction_z);
    glEnable(GL_DEPTH_TEST);
    glClearColor(0.52f, 0.72f, 0.73f, 1.f);
    frame(program, (GLsizei)(mesh.len / 6), 320, 180);
    frame(program, (GLsizei)(mesh.len / 6), 180, 320);
    glDeleteBuffers(1, &buffer);
    glDeleteVertexArrays(1, &vao);
    glDeleteProgram(program);
    eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
    eglDestroyContext(display, context);
    eglDestroySurface(display, surface);
    eglTerminate(display);
}
