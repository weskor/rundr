//! The macOS engine: `AVSpeechSynthesizer`. One synthesizer and delegate per utterance, so what a delegate reports is always about the
//! utterance it was made for (its `serial`); the one before is stopped and let go of. The callbacks come on the main run loop or another
//! thread, and are posted to the window's state (`Host::post`): nothing here waits for the voice.

use rundr_feature_walkthrough::speech::{Engine, Event, Voice};
use crate::state::Host;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_avf_audio::{
    AVSpeechBoundary, AVSpeechSynthesisVoice, AVSpeechSynthesizer, AVSpeechSynthesizerDelegate, AVSpeechUtterance, AVSpeechUtteranceDefaultSpeechRate,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSRange, NSString};
use std::sync::Arc;

/// Where a delegate reports to: the utterance's serial and what happened.
type Sink = Arc<dyn Fn(u64, Event) + Send + Sync>;

struct Ivars {
    serial: u64,
    sink: Sink,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl AVSpeechSynthesizerDelegate for Delegate {
        #[unsafe(method(speechSynthesizer:didStartSpeechUtterance:))]
        fn did_start(&self, _synth: &AVSpeechSynthesizer, _utterance: &AVSpeechUtterance) {
            self.report(Event::Started);
        }

        #[unsafe(method(speechSynthesizer:didFinishSpeechUtterance:))]
        fn did_finish(&self, _synth: &AVSpeechSynthesizer, _utterance: &AVSpeechUtterance) {
            self.report(Event::Finished);
        }

        #[unsafe(method(speechSynthesizer:didCancelSpeechUtterance:))]
        fn did_cancel(&self, _synth: &AVSpeechSynthesizer, _utterance: &AVSpeechUtterance) {
            self.report(Event::Cancelled);
        }

        #[unsafe(method(speechSynthesizer:willSpeakRangeOfSpeechString:utterance:))]
        fn will_speak(&self, _synth: &AVSpeechSynthesizer, range: NSRange, _utterance: &AVSpeechUtterance) {
            self.report(Event::Word { start: range.location, len: range.length });
        }
    }
);

// SAFETY: the only state is the serial and the sink, both `Send + Sync`; the methods only call the sink.
unsafe impl Send for Delegate {}
unsafe impl Sync for Delegate {}

impl Delegate {
    fn new(serial: u64, sink: Sink) -> Retained<Delegate> {
        let this = Delegate::alloc().set_ivars(Ivars { serial, sink });
        unsafe { msg_send![super(this), init] }
    }

    fn report(&self, event: Event) {
        let ivars = self.ivars();
        (ivars.sink)(ivars.serial, event);
    }
}

/// The utterance being spoken: its synthesizer, and the delegate (which the synthesizer holds weakly).
struct Live {
    synth: Retained<AVSpeechSynthesizer>,
    _delegate: Retained<Delegate>,
}

pub struct Mac {
    sink: Sink,
    live: Option<Live>,
}

impl Mac {
    pub fn new(host: Host) -> Mac {
        let sink: Sink = Arc::new(move |serial, event| host.post(move |s, tx| s.speech_event(serial, event, tx)));
        Mac { sink, live: None }
    }
}

impl Engine for Mac {
    fn speak(&mut self, serial: u64, text: &str, rate: f32, voice: &str, language: &str) {
        self.stop();
        let delegate = Delegate::new(serial, self.sink.clone());
        // SAFETY: plain calls on objects this function made; the delegate outlives the synthesizer's use of it (both are held in `Live`).
        unsafe {
            let utterance = AVSpeechUtterance::speechUtteranceWithString(&NSString::from_str(text));
            utterance.setRate(rate);
            let chosen = (!voice.is_empty()).then(|| AVSpeechSynthesisVoice::voiceWithIdentifier(&NSString::from_str(voice))).flatten();
            let chosen = chosen.or_else(|| AVSpeechSynthesisVoice::voiceWithLanguage(Some(&NSString::from_str(language))));
            utterance.setVoice(chosen.as_deref());
            let synth = AVSpeechSynthesizer::new();
            synth.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            synth.speakUtterance(&utterance);
            self.live = Some(Live { synth, _delegate: delegate });
        }
    }

    fn pause(&mut self) {
        if let Some(live) = &self.live {
            // SAFETY: a plain call on the synthesizer held in `live`.
            unsafe { live.synth.pauseSpeakingAtBoundary(AVSpeechBoundary::Immediate) };
        }
    }

    fn resume(&mut self) {
        if let Some(live) = &self.live {
            // SAFETY: as in `pause`.
            unsafe { live.synth.continueSpeaking() };
        }
    }

    fn stop(&mut self) {
        if let Some(live) = self.live.take() {
            // SAFETY: as in `pause`. The delegate is let go of first: what the stop cancels is not reported.
            unsafe {
                live.synth.setDelegate(None);
                live.synth.stopSpeakingAtBoundary(AVSpeechBoundary::Immediate);
            }
        }
    }
}

impl Drop for Mac {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The rate of 1x: the system's own default.
pub fn default_rate() -> f32 {
    // SAFETY: a constant the framework defines.
    unsafe { AVSpeechUtteranceDefaultSpeechRate }
}

/// The voices installed on this computer.
pub fn voices() -> Vec<Voice> {
    // SAFETY: plain class calls.
    let list = unsafe { AVSpeechSynthesisVoice::speechVoices() };
    list.iter().map(|v| unsafe { Voice { id: v.identifier().to_string(), name: v.name().to_string(), language: v.language().to_string() } }).collect()
}

/// The system's language, as a language tag (`en-US`).
pub fn system_language() -> String {
    // SAFETY: a plain class call.
    unsafe { AVSpeechSynthesisVoice::currentLanguageCode().to_string() }
}

/// The engine, for the window to speak with.
pub fn engine(host: Host) -> Option<Box<dyn Engine>> {
    Some(Box::new(Mac::new(host)))
}

/// Whether this platform has an engine at all.
pub const AVAILABLE: bool = true;
