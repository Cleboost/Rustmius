package com.rustmius.android

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.text.InputType
import android.util.TypedValue
import android.view.GestureDetector
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.OverScroller
import kotlin.math.abs
import uniffi.rustmius_mobile.Key
import uniffi.rustmius_mobile.Screen
import uniffi.rustmius_mobile.Session
import uniffi.rustmius_mobile.ThemeItem

private const val RESIZE_DELAY_MS = 150L

private val KEYS = mapOf(
    KeyEvent.KEYCODE_ENTER to Key.ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER to Key.ENTER,
    KeyEvent.KEYCODE_DEL to Key.BACKSPACE, KeyEvent.KEYCODE_FORWARD_DEL to Key.DELETE,
    KeyEvent.KEYCODE_TAB to Key.TAB, KeyEvent.KEYCODE_ESCAPE to Key.ESCAPE,
    KeyEvent.KEYCODE_DPAD_UP to Key.UP, KeyEvent.KEYCODE_DPAD_DOWN to Key.DOWN,
    KeyEvent.KEYCODE_DPAD_LEFT to Key.LEFT, KeyEvent.KEYCODE_DPAD_RIGHT to Key.RIGHT,
    KeyEvent.KEYCODE_MOVE_HOME to Key.HOME, KeyEvent.KEYCODE_MOVE_END to Key.END,
    KeyEvent.KEYCODE_PAGE_UP to Key.PAGE_UP, KeyEvent.KEYCODE_PAGE_DOWN to Key.PAGE_DOWN,
)

/** Draws a terminal screen in a fixed-width font. */
class TerminalPainter {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = Typeface.MONOSPACE }
    private val fill = Paint()
    var cellWidth = 0f
        private set
    var cellHeight = 0f
        private set
    var textSize: Float
        get() = paint.textSize
        set(value) {
            paint.textSize = value
            cellWidth = paint.measureText("M")
            cellHeight = paint.fontSpacing
        }

    fun draw(canvas: Canvas, screen: Screen, theme: ThemeItem) {
        for (run in screen.runs) {
            val x = run.col.toInt() * cellWidth
            val y = run.row.toInt() * cellHeight
            if (run.bg != theme.background) {
                fill.color = run.bg.toInt()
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
            // Translucent, so the character under it stays readable.
            fill.color = theme.cursor.toInt() and 0xFFFFFF or (0x99 shl 24)
            val x = screen.cursorCol.toInt() * cellWidth
            val y = screen.cursorRow.toInt() * cellHeight
            canvas.drawRect(x, y, x + cellWidth, y + cellHeight, fill)
        }
    }
}

/** Draws the terminal and turns keyboard and touch input into session calls. */
@SuppressLint("ViewConstructor")
class TerminalView(context: Context, private val session: Session, private val appearance: Appearance) : View(context) {
    var theme = appearance.terminal
        set(value) {
            field = value
            setBackgroundColor(value.background.toInt())
            invalidate()
        }

    /** Returns whether the on-screen Ctrl and Alt are active, and releases them. */
    var takeModifiers: () -> Pair<Boolean, Boolean> = { false to false }

    /** Called when text becomes selected or stops being selected. */
    var onSelection: (Boolean) -> Unit = {}
    private var selected = false

    /** Called when older output comes into view, and when the end does again. */
    var onScrolled: (Boolean) -> Unit = {}
    private var scrolled = false
    private val fling = OverScroller(context)
    private var flingLine = 0

    /** Where the finger was at the last arrow key, while it is held down after a long press. */
    private var held: Pair<Float, Float>? = null

    private fun px(sp: Float) = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, sp, resources.displayMetrics)
    private val painter = TerminalPainter()
    private val cellWidth get() = painter.cellWidth
    private val cellHeight get() = painter.cellHeight
    private var scrollRest = 0f

    /** Whether the last drag moved our history, rather than being sent to a program. */
    private var ownHistory = false

    init {
        isFocusableInTouchMode = true
        keepScreenOn = true
        painter.textSize = px(appearance.textSize)
        setBackgroundColor(theme.background.toInt())
    }

    private fun updateGrid() {
        if (width == 0 || height == 0) return
        val cols = (width / cellWidth).toInt().coerceAtLeast(2)
        val rows = (height / cellHeight).toInt().coerceAtLeast(2)
        session.resize(cols.toUInt(), rows.toUInt())
        invalidate()
    }

    private val resize = Runnable(::updateGrid)

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        // The keyboard's animation changes the height on every frame; tell the server once.
        removeCallbacks(resize)
        if (oldw == 0) updateGrid() else postDelayed(resize, RESIZE_DELAY_MS)
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(resize)
        super.onDetachedFromWindow()
    }

    override fun onDraw(canvas: Canvas) {
        val screen = session.screen(theme.id)
        painter.draw(canvas, screen, theme)
        val now = screen.scrolled > 0u
        if (now != scrolled) {
            scrolled = now
            post { onScrolled(now) }
        }
    }

    override fun computeScroll() {
        if (!fling.computeScrollOffset()) return
        val line = (fling.currY / cellHeight).toInt()
        val lines = line - flingLine
        flingLine = line
        // Stops at either end, or if a program took over the screen.
        if (lines != 0 && !session.scroll(lines, 0u, 0u)) fling.forceFinished(true)
        postInvalidateOnAnimation()
    }

    fun scrollToBottom() {
        fling.forceFinished(true)
        session.scrollToBottom()
        invalidate()
    }

    private fun cell(e: MotionEvent) = Pair(
        (e.x / cellWidth).toInt().coerceIn(0, (width / cellWidth).toInt().coerceAtLeast(1) - 1).toUInt(),
        (e.y / cellHeight).toInt().coerceIn(0, (height / cellHeight).toInt().coerceAtLeast(1) - 1).toUInt(),
    )

    fun clearSelection() {
        if (!selected) return
        selected = false
        session.clearSelection()
        onSelection(false)
        invalidate()
    }

    /** Selects the next match of [text]. Returns whether there is any. */
    fun find(text: String, older: Boolean): Boolean {
        fling.forceFinished(true)
        val found = session.find(text, older)
        if (found != selected) {
            selected = found
            onSelection(found)
        }
        invalidate()
        return found
    }

    fun showKeyboard() {
        requestFocus()
        context.getSystemService(InputMethodManager::class.java).showSoftInput(this, 0)
    }

    private fun type(text: String) {
        if (text.isEmpty()) return
        clearSelection()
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
            fling.forceFinished(true)
            scrollRest = 0f
            ownHistory = false
            return true
        }

        override fun onSingleTapUp(e: MotionEvent): Boolean {
            if (selected) clearSelection() else performClick()
            return true
        }

        override fun onLongPress(e: MotionEvent) {
            val (col, row) = cell(e)
            session.selectWord(col, row)
            selected = true
            held = e.x to e.y
            performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            onSelection(true)
            invalidate()
        }

        override fun onScroll(e1: MotionEvent?, e2: MotionEvent, dx: Float, dy: Float): Boolean {
            val (col, row) = cell(e2)
            if (selected) {
                session.selectTo(col, row)
                invalidate()
                return true
            }
            scrollRest -= dy
            val lines = (scrollRest / cellHeight).toInt()
            if (lines != 0) {
                scrollRest -= lines * cellHeight
                ownHistory = session.scroll(lines, col, row)
                invalidate()
            }
            return true
        }

        override fun onFling(e1: MotionEvent?, e2: MotionEvent, vx: Float, vy: Float): Boolean {
            if (selected || !ownHistory) return true
            flingLine = 0
            fling.fling(0, 0, 0, vy.toInt(), 0, 0, Int.MIN_VALUE, Int.MAX_VALUE)
            postInvalidateOnAnimation()
            return true
        }
    })

    private val pinch = ScaleGestureDetector(context, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScale(detector: ScaleGestureDetector): Boolean {
            painter.textSize = (painter.textSize * detector.scaleFactor).coerceIn(px(7f), px(30f))
            invalidate()
            return true
        }

        override fun onScaleEnd(detector: ScaleGestureDetector) {
            appearance.textSize = painter.textSize / px(1f)
            updateGrid()
        }
    })

    /** Press, hold and slide: one arrow key for every step the finger moves. */
    private fun pressArrows(event: MotionEvent, x: Float, y: Float) {
        val step = px(16f)
        val dx = event.x - x
        val dy = event.y - y
        val horizontal = abs(dx) > abs(dy)
        val steps = ((if (horizontal) dx else dy) / step).toInt()
        if (steps == 0) return
        clearSelection()
        val key = if (horizontal) (if (steps > 0) Key.RIGHT else Key.LEFT) else (if (steps > 0) Key.DOWN else Key.UP)
        repeat(abs(steps)) { session.press(key) }
        performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        held = if (horizontal) x + steps * step to event.y else event.x to y + steps * step
    }

    override fun performClick(): Boolean {
        super.performClick()
        showKeyboard()
        return true
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_MOVE -> held?.let { (x, y) -> pressArrows(event, x, y) }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> held = null
        }
        pinch.onTouchEvent(event)
        if (!pinch.isInProgress) gestures.onTouchEvent(event)
        return true
    }
}
