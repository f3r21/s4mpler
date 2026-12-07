// PROTOTYPE (M0-06): C ABI over SignalsmithStretch::exact for the Rust spike.
#include "signalsmith-stretch/signalsmith-stretch.h"

extern "C" {

// Stretches `in_frames` frames of planar `channels`-channel audio into exactly
// `out_frames` frames. `input` and `output` hold one contiguous block per
// channel. Returns 0 on success, 1 if the input is too short for `exact`.
int s4_stretch_exact(const float *input, int in_frames, float *output, int out_frames, int channels, float sample_rate) {
	signalsmith::stretch::SignalsmithStretch<float> stretch(42);
	stretch.presetDefault(channels, sample_rate);

	struct Planar {
		float *base;
		int frames;
		float *operator[](int c) const { return base + c * frames; }
	};
	Planar in{const_cast<float *>(input), in_frames};
	Planar out{output, out_frames};
	return stretch.exact(in, in_frames, out, out_frames) ? 0 : 1;
}

}
