package lab.a11y;

import android.media.AudioFormat;
import android.speech.tts.SynthesisCallback;
import android.speech.tts.SynthesisRequest;
import android.speech.tts.TextToSpeech;
import android.speech.tts.TextToSpeechService;

/** Writes down what a screen reader says and plays 20 ms of silence. */
public class Voice extends TextToSpeechService {
    @Override protected int onIsLanguageAvailable(String lang, String country, String variant) {
        return "eng".equals(lang) || "en".equals(lang) ? TextToSpeech.LANG_COUNTRY_AVAILABLE : TextToSpeech.LANG_NOT_SUPPORTED;
    }
    @Override protected String[] onGetLanguage() { return new String[] {"eng", "USA", ""}; }
    @Override protected int onLoadLanguage(String lang, String country, String variant) { return onIsLanguageAvailable(lang, country, variant); }
    @Override protected void onStop() { }
    @Override protected void onSynthesizeText(SynthesisRequest request, SynthesisCallback callback) {
        Reader.note("SAY", String.valueOf(request.getCharSequenceText()));
        callback.start(16000, AudioFormat.ENCODING_PCM_16BIT, 1);
        callback.audioAvailable(new byte[640], 0, 640);
        callback.done();
    }
}
