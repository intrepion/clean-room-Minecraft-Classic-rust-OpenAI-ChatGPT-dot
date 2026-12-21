package com.intrepion.ochrereach

import android.opengl.GLES20.*
import android.opengl.GLES30.glBindVertexArray
import android.opengl.GLES30.glGenVertexArrays
import android.opengl.GLSurfaceView
import java.nio.FloatBuffer
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10

/** Island renderer. The GL thread owns its context and receives no Rust handle. */
internal class TerrainRenderer(
    initialVertices: FloatBuffer,
    initialCamera: FloatArray,
    private val vertexSource: String,
    private val fragmentSource: String,
) : GLSurfaceView.Renderer {
    private var program = 0
    private var vao = 0
    private var vbo = 0
    private var vertexCount = 0
    private var eye = -1
    private var direction = -1
    private var inverseAspect = -1
    private var scale = 1f
    private var drawable = false
    private var latestVertices = initialVertices
    private var uploadedVertices: FloatBuffer? = null
    private val latestCamera = initialCamera.copyOf()
    private val drawCamera = FloatArray(6)

    fun updateCamera(camera: FloatArray) {
        synchronized(latestCamera) { camera.copyInto(latestCamera) }
    }

    fun updateTerrain(vertices: FloatBuffer) {
        synchronized(latestCamera) { latestVertices = vertices }
    }

    /** A restored world must present its new mesh and camera in the same frame. */
    fun updateWorld(vertices: FloatBuffer, camera: FloatArray) {
        synchronized(latestCamera) {
            latestVertices = vertices
            camera.copyInto(latestCamera)
        }
    }

    override fun onSurfaceCreated(unused: GL10?, config: EGLConfig?) {
        // A recreated context has no previous program or buffer handles.
        program = glCreateProgram()
        check(program != 0) { "Could not create the terrain program" }
        for ((type, source) in arrayOf(GL_VERTEX_SHADER to vertexSource, GL_FRAGMENT_SHADER to fragmentSource)) {
            val shader = glCreateShader(type)
            check(shader != 0) { "Could not create the terrain shader" }
            glShaderSource(shader, source)
            glCompileShader(shader)
            val status = IntArray(1)
            glGetShaderiv(shader, GL_COMPILE_STATUS, status, 0)
            check(status[0] == GL_TRUE) { glGetShaderInfoLog(shader) }
            glAttachShader(program, shader)
            glDeleteShader(shader)
        }
        glLinkProgram(program)
        val handles = IntArray(1)
        glGetProgramiv(program, GL_LINK_STATUS, handles, 0)
        check(handles[0] == GL_TRUE) { glGetProgramInfoLog(program) }
        eye = glGetUniformLocation(program, "eye")
        direction = glGetUniformLocation(program, "direction")
        inverseAspect = glGetUniformLocation(program, "inverseAspect")
        check(eye >= 0 && direction >= 0 && inverseAspect >= 0)

        glGenVertexArrays(1, handles, 0)
        vao = handles[0]
        glBindVertexArray(vao)
        glGenBuffers(1, handles, 0)
        vbo = handles[0]
        glBindBuffer(GL_ARRAY_BUFFER, vbo)
        uploadedVertices = null
        for (index in 0..1) {
            glEnableVertexAttribArray(index)
            glVertexAttribPointer(index, 3, GL_FLOAT, false, 24, index * 12)
        }
        glEnable(GL_DEPTH_TEST)
        glClearColor(0.52f, 0.72f, 0.73f, 1f)
        check(glGetError() == GL_NO_ERROR) { "Could not set up the island renderer" }
        drawable = false
    }

    override fun onSurfaceChanged(unused: GL10?, width: Int, height: Int) {
        drawable = width > 0 && height > 0
        if (!drawable) return
        glViewport(0, 0, width, height)
        scale = height.toFloat() / width
    }

    override fun onDrawFrame(unused: GL10?) {
        if (!drawable) return
        glClear(GL_COLOR_BUFFER_BIT or GL_DEPTH_BUFFER_BIT)
        glUseProgram(program)
        glBindVertexArray(vao)
        val mesh = synchronized(latestCamera) {
            latestCamera.copyInto(drawCamera)
            latestVertices
        }
        if (mesh !== uploadedVertices) {
            glBindBuffer(GL_ARRAY_BUFFER, vbo)
            vertexCount = mesh.remaining() / 6
            glBufferData(GL_ARRAY_BUFFER, vertexCount * 24, mesh, GL_STATIC_DRAW)
            check(glGetError() == GL_NO_ERROR) { "Could not upload the island terrain" }
            uploadedVertices = mesh
        }
        glUniform3fv(eye, 1, drawCamera, 0)
        glUniform3fv(direction, 1, drawCamera, 3)
        glUniform1f(inverseAspect, scale)
        glDrawArrays(GL_TRIANGLES, 0, vertexCount)
    }
}
