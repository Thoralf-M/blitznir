# Prompt and pattern vectors

Golden copies of the built-in prompts, and the input/output vectors the core
tests check against (crates/core/src/tasks/tests.rs, llm/tests.rs). Each
value ends where its closing fence starts: no trailing newline. A changed
prompt changes here too, on purpose.

## Chat with a selection

```text
You are a helpful assistant. The user is working on the text shown below. Answer their questions about it — explain, clarify, shorten, reword, translate, debug, or discuss it as they ask. Keep answers concise and in the same language as the user's message. Do not re-emit the whole text unless explicitly asked.

TEXT:
{text}
```

## Chat without a selection

```text
You are a helpful assistant. Answer the user's questions concisely, in the same language they use.
```

## Image rewrite

Nothing selected: the image(s) are the input. `{task}` is one of the two blocks after it.

```text
The attached image(s) are a screenshot, photo or scan, usually of text. Read any text carefully. {task}
Output ONLY the result, as plain text: no commentary, no notes, no headings, no options.
```

The task with an instruction:

```text
Then follow this instruction on it: "{instruction}".
```

The task without one:

```text
Transcribe it faithfully, silently fixing dictation/OCR artifacts, punctuation and obvious typos, and do not describe the image. If the image(s) hold no readable text, describe what they show instead.
```

With a selected text, the image(s) are context instead: this goes before the rewrite's own prompt.

```text
The attached image(s) are context: use what they show where it helps with the task below. Do not transcribe or describe them.
```

## Translate

The instruction, then rendered with home German and other English.

```text
First decide silently whether the text is {home}. If it is {home}, translate it into {other}. If it is in any other language, translate it into {home}. Never output the text in its original language. Preserve the meaning, tone, formatting and level of formality. Output only the translation, nothing else.
```

```text
First decide silently whether the text is German. If it is German, translate it into English. If it is in any other language, translate it into German. Never output the text in its original language. Preserve the meaning, tone, formatting and level of formality. Output only the translation, nothing else.
```

## Model filter

Case-insensitive, searched anywhere in a model id; a hit hides the model.

```text
(^|[-_/@])(mtp|draft|drafter|dflash\d*)([-_/@.]|$)|assistant$|(tts|asr|whisper|parakeet|embed)|@\?$
```

Vectors `[id, offered]`:

```json
["gemma-4-12b-it", true]
["gemma-4-12b-it@?", false]
["gemma4-assistant", false]
["mtp-gemma-4-12b-it.gguf", false]
["gemma-4-12b-it-MTP", false]
["Qwen3.8-27B-DFlash2", false]
["qwen3.8-27b-dflash", false]
["qwen-dflash-drafter", false]
["mistral-small-draft", false]
["mistral-small-drafts", true]
["llama-3-8b@draft.gguf", false]
["some-assistant", false]
["assistant-v2", true]
["text-embedding-nomic-embed-text-v1.5", false]
["bge-m3-embedding", false]
["parakeet-tdt-0.6b-v3", false]
["whisper-large-v3", false]
["kokoro-tts", false]
["qwen3-asr-1.7b", false]
["Ornith-35B-A3B-OptiQ", true]
["Qwen3.8-27B-oQ4e-mtp", false]
["gemma-4-e4b-it-mlx@6bit", true]
["gpt-oss-20b", true]
["multiple-choice-7b", true]
["fasttsmodel", false]
["", true]
```

## Unwrap

Vectors `[answer, unwrapped]`:

~~~~json
["  plain answer  ", "plain answer"]
["```\ncode\n```", "code"]
["```python\nprint(1)\n```", "print(1)"]
["```text\nHello there\n```  ", "Hello there"]
["```\nno closing fence", "no closing fence"]
["```json{\"a\":1}```", "{\"a\":1}"]
["```c++\nx\n```", "x"]
["\"quoted\"", "quoted"]
["'single'", "single"]
["“curly”", "“curly”"]
["“same“", "same"]
["\"  padded  \"", "padded"]
["\"", "\""]
["\"a\"b\"", "a\"b"]
["```\n\"both\"\n```", "both"]
["'", "'"]
["", ""]
["It's fine", "It's fine"]
["\"unbalanced", "\"unbalanced"]
["```\n```", ""]
~~~~

## Fix

`[wake] fix`: the text Blitznir typed, edited as a dictated instruction says.

```text
Rewrite the TEXT so that it follows the INSTRUCTION. Both were dictated; the instruction is never part of the text. Apply the instruction fully (it may delete, replace, rewrite or translate parts), and copy every part it does not mention unchanged.

Output ONLY the resulting text. If nothing is left, output exactly [EMPTY].

INSTRUCTION:
{instruction}

TEXT:
{text}
```
