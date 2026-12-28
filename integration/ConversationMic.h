// C exports of the bundled Hex voice-processing bridge, linked in the same
// executable. Stop closes its callback gate before returning.
#include <stdint.h>
#include <stddef.h>
typedef void (*FlowVoiceTap)(void *, const float *, intptr_t, uint64_t, uint32_t);
void *hex_voice_processing_start(const char *, FlowVoiceTap, void (*)(void *), void *, double *, uint32_t *, char **);
int32_t hex_voice_processing_begin(void *, char **);
void hex_voice_processing_stop(void *);

// Open once per mic session. Serialize calls on the same worker as capture.
// Feed mono floats at one fixed input rate. The result is the latest 32 ms
// frame: 1 speech, 0 silence, 2 no new frame, -1 unavailable (close session).
void *flow_vad_open(void);
int32_t flow_vad_feed(void *session, const float *samples, intptr_t count, uint32_t rate);
void flow_vad_close(void *session);
