package com.rustmius.android

import android.content.pm.ApplicationInfo
import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
import android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import android.hardware.biometrics.BiometricPrompt
import android.os.Bundle
import android.os.CancellationSignal
import android.os.SystemClock
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

private const val LOCK_AFTER_MS = 60_000L

class MainActivity : ComponentActivity() {
    private var unlocked by mutableStateOf(false)
    private var lockError by mutableStateOf<String?>(null)
    private var leftAt = 0L
    private var prompting = false

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        enableEdgeToEdge()
        // Hides terminals and secrets from screenshots and recent apps, except in debug builds.
        if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0) {
            window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
        setContent {
            RustmiusTheme((application as App).appearance) {
                Surface(Modifier.fillMaxSize()) {
                    if (unlocked) Main(application as App) else Locked()
                }
            }
        }
    }

    @androidx.compose.runtime.Composable
    private fun Locked() = Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp),
        Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
        Alignment.CenterHorizontally,
    ) {
        Image(painterResource(R.drawable.logo), null, Modifier.size(112.dp))
        Text(stringResource(R.string.locked), style = MaterialTheme.typography.headlineSmall)
        lockError?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center) }
        Button(::unlock) {
            Glyph(Glyphs.Fingerprint, 20.dp)
            Spacer(Modifier.width(8.dp))
            Text(stringResource(R.string.unlock_short))
        }
    }

    override fun onStart() {
        super.onStart()
        if (leftAt != 0L && SystemClock.elapsedRealtime() - leftAt > LOCK_AFTER_MS) unlocked = false
    }

    override fun onResume() {
        super.onResume()
        if (!unlocked && lockError == null) unlock()
    }

    override fun onStop() {
        super.onStop()
        leftAt = SystemClock.elapsedRealtime()
    }

    private fun unlock() {
        if (prompting) return
        if (!getSystemService(android.app.KeyguardManager::class.java).isDeviceSecure) {
            lockError = getString(R.string.no_lock)
            return
        }
        prompting = true
        BiometricPrompt.Builder(this)
            .setTitle(getString(R.string.unlock))
            .setAllowedAuthenticators(BIOMETRIC_STRONG or DEVICE_CREDENTIAL)
            .build()
            .authenticate(CancellationSignal(), mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                    prompting = false
                    lockError = null
                    unlocked = true
                }

                override fun onAuthenticationError(code: Int, message: CharSequence) {
                    prompting = false
                    lockError = message.toString()
                }
            })
    }
}
