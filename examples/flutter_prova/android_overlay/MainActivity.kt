package dev.motor.flutter_prova

import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import android.os.Bundle
import android.view.WindowManager
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

// Só para a prova: mantém a tela ligada durante a medição e informa bateria/temperatura (o Dart puro não lê isso).
class MainActivity : FlutterActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "dev.motor.prova/bateria")
            .setMethodCallHandler { call, result ->
                if (call.method != "estado") {
                    result.notImplemented()
                    return@setMethodCallHandler
                }
                val i = registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
                if (i == null) {
                    result.error("sem_bateria", "sem intent de bateria", null)
                    return@setMethodCallHandler
                }
                val nivel = i.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
                val escala = i.getIntExtra(BatteryManager.EXTRA_SCALE, -1)
                val mapa = HashMap<String, Any>()
                mapa["nivel"] = if (escala > 0) nivel * 100 / escala else -1
                mapa["temperatura_decimos_c"] = i.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, -1)
                mapa["plugado"] = i.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0)
                mapa["status"] = i.getIntExtra(BatteryManager.EXTRA_STATUS, -1)
                result.success(mapa)
            }
    }
}
