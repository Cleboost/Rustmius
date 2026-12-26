package com.rustmius.android

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.text.InputType
import android.view.GestureDetector
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import uniffi.rustmius_mobile.Key
import uniffi.rustmius_mobile.Session

private const val BACKGROUND = 0xFF0F1117.toInt()
private const val CURSOR = 0x99E6EAF2.toInt()

private val KEYS = mapOf(
    KeyEvent.KEYCODE_ENTER to Key.ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER to Key.ENTER,
    KeyEvent.KEYCODE_DEL to Key.BACKSPACE, KeyEvent.KEYCODE_FORWARD_DEL to Key.DELETE,
    KeyEvent.KEYCODE_TAB to Key.TAB, KeyEvent.KEYCODE_ESCAPE to Key.ESCAPE,
    KeyEvent.KEYCODE_DPAD_UP to Key.UP, KeyEvent.KEYCODE_DPAD_DOWN to Key.DOWN,
    KeyEvent.KEYCODE_DPAD_LEFT to Key.LEFT, KeyEvent.KEYCODE_DPAD_RIGHT to Key.RIGHT,
    KeyEvent.KEYCODE_MOVE_HOME to Key.HOME, KeyEvent.KEYCODE_MOVE_END to Key.END,
    KeyEvent.KEYCODE_PAGE_UP to Key.PAGE_UP, KeyEvent.KEYCODE_PAGE_DOWN to Key.PAGE_DOWN,
)

/** Draws the terminal and turns keyboard and touch input into session calls. */
@SuppressLint("ViewConstructor")
class TerminalView(context: Context, private val session: Session) : View(context) {
    /** Returns whether the on-screen Ctrl and Alt are active, and releases them. */
    var takeModifiers: () -> Pair<Boolean, Boolean> = { false to false }

    private val density = resources.displayMetrics.density
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.MONOSPACE
        textSize = 13 * density
    }
    private val fill = Paint()
    private var cellWidth = 0f
    private var cellHeight = 0f
    private var scrollRest = 0f

    init {
        isFocusableInTouchMode = true
        keepScreenOn = true
        measureCell()
    }

    private fun measureCell() {
        cellWidth = paint.measureText("M")
        cellHeight = paint.fontSpacing
    }

    private fun updateGrid() {
        if (width == 0 || height == 0) return
        val cols = (width / cellWidth).toInt().coerceAtLeast(2)
        val rows = (height / cellHeight).toInt().coerceAtLeast(2)
        session.resize(cols.toUInt(), rows.toUInt())
        invalidate()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) = updateGrid()

    override fun onDraw(canvas: Canvas) {
        canvas.drawColor(BACKGROUND)
        val screen = session.screen()
        for (run in screen.runs) {
            val x = run.col.toInt() * cellWidth
            val y = run.row.toInt() * cellHeight
            val bg = run.bg.toInt()
            if (bg != BACKGROUND) {
                fill.color = bg
                canvas.drawRect(x, y, x + run.cells.toInt() * cellWidth, y + cellHeight, fill)
            }
            paint.color = run.fg.toInt()
            paint.isFakeBoldText = run.bold
            paint.isUnderlineText = run.underline
            val baseline = y - paint.fontMetrics.ascent
            if (run.text.length == run.cells.toInt()) {
                // Cell by cell: fallback fonts may have other widths.
                for (i in run.text.indices) {
                    if (run.text[i] != ' ' || run.underline) {
                        canvas.drawText(run.text, i, i + 1, x + i * cellWidth, baseline, paint)
                    }
                }
            } else {
                canvas.drawText(run.text, x, baseline, paint)
            }
        }
        if (screen.cursorVisible) {
            fill.color = CURSOR
            val x = screen.cursorCol.toInt() * cellWidth
            val y = screen.cursorRow.toInt() * cellHeight
            canvas.drawRect(x, y, x + cellWidth, y + cellHeight, fill)
        }
    }

    fun showKeyboard() {
        requestFocus()
        context.getSystemService(InputMethodManager::class.java).showSoftInput(this, 0)
    }

    private fun type(text: String) {
        if (text.isEmpty()) return
        val (ctrl, alt) = takeModifiers()
        session.typeText(text, ctrl, alt)
    }

    override fun onCheckIsTextEditor() = true

    override fun onCreateInputConnection(info: EditorInfo): InputConnection {
        // The password type stops keyboards from correcting, predicting or learning commands.
        info.inputType = InputType.TYPE_CLASS_TEXT or
            InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        info.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_FULLSCREEN or
            EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING or EditorInfo.IME_ACTION_NONE
        return object : BaseInputConnection(this, false) {
            private var composing = ""

            override fun commitText(text: CharSequence, position: Int): Boolean {
                composing = ""
                type(text.toString())
                return true
            }

            override fun setComposingText(text: CharSequence, position: Int): Boolean {
                composing = text.toString()
                return true
            }

            override fun finishComposingText(): Boolean {
                val text = composing
                composing = ""
                type(text)
                return true
            }

            override fun deleteSurroundingText(before: Int, after: Int): Boolean {
                repeat(before) { session.press(Key.BACKSPACE) }
                repeat(after) { session.press(Key.DELETE) }
                return true
            }
        }
    }

    override fun onKeyDown(code: Int, event: KeyEvent): Boolean {
        KEYS[code]?.let {
            session.press(it)
            return true
        }
        val char = event.getUnicodeChar(event.metaState and KeyEvent.META_CTRL_MASK.inv() and KeyEvent.META_ALT_LEFT_ON.inv())
        if (char == 0 || char and android.view.KeyCharacterMap.COMBINING_ACCENT != 0) {
            return super.onKeyDown(code, event)
        }
        val (ctrl, alt) = takeModifiers()
        val altLeft = event.metaState and KeyEvent.META_ALT_LEFT_ON != 0
        session.typeText(String(Character.toChars(char)), ctrl || event.isCtrlPressed, alt || altLeft)
        return true
    }

    private val gestures = GestureDetector(context, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(e: MotionEvent): Boolean {
            scrollRest = 0f
            return true
        }

        override fun onSingleTapUp(e: MotionEvent): Boolean {
            performClick()
            return true
        }

        override fun onScroll(e1: MotionEvent?, e2: MotionEvent, dx: Float, dy: Float): Boolean {
            scrollRest -= dy
            val lines = (scrollRest / cellHeight).toInt()
            if (lines != 0) {
                scrollRest -= lines * cellHeight
                session.scroll(lines)
                invalidate()
            }
            return true
        }
    })

    private val pinch = ScaleGestureDetector(context, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScale(detector: ScaleGestureDetector): Boolean {
            paint.textSize = (paint.textSize * detector.scaleFactor).coerceIn(7 * density, 30 * density)
            measureCell()
            invalidate()
            return true
        }

        override fun onScaleEnd(detector: ScaleGestureDetector) = updateGrid()
    })

    override fun performClick(): Boolean {
        super.performClick()
        showKeyboard()
        return true
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        pinch.onTouchEvent(event)
        if (!pinch.isInProgress) gestures.onTouchEvent(event)
        return true
    }
}
