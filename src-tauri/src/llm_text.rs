//! Text in and out of an engine, the way GreenCube asks for it. llama-cpp-2
//! 0.1.157 moved these calls from the model to its vocabulary, which answers
//! in bytes. Kept here as they were, so a newer llama.cpp changes one file and
//! not every caller.

use std::num::NonZeroU16;

use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::token::LlamaToken;

/// Whether the engine's start token goes in front of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddBos {
    Always,
    Never,
}

/// Whether special tokens come out as their text or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special {
    Tokenize,
    Plaintext,
}

#[derive(Debug)]
pub struct TextError(String);

impl std::fmt::Display for TextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TextError {}

pub trait ModelText {
    fn str_to_token(&self, text: &str, add_bos: AddBos) -> Result<Vec<LlamaToken>, TextError>;
    /// One token's text. A character split across tokens comes out whole with
    /// the token that ends it: `decoder` keeps the first half meanwhile.
    fn token_to_piece(
        &self,
        token: LlamaToken,
        decoder: &mut encoding_rs::Decoder,
        special: bool,
        lstrip: Option<NonZeroU16>,
    ) -> Result<String, TextError>;
    fn token_to_str(&self, token: LlamaToken, special: Special) -> Result<String, TextError>;
    fn is_eog_token(&self, token: LlamaToken) -> bool;
}

impl ModelText for LlamaModel {
    fn str_to_token(&self, text: &str, add_bos: AddBos) -> Result<Vec<LlamaToken>, TextError> {
        // As before: text llama.cpp would read as ending early is refused.
        if text.contains('\0') {
            return Err(TextError("the text holds a NUL character".to_string()));
        }
        Ok(self.vocab().tokenize(text.as_bytes(), add_bos == AddBos::Always, true))
    }

    fn token_to_piece(
        &self,
        token: LlamaToken,
        decoder: &mut encoding_rs::Decoder,
        special: bool,
        lstrip: Option<NonZeroU16>,
    ) -> Result<String, TextError> {
        let bytes = self.vocab().token_to_piece(token, special, lstrip);
        let capacity = decoder
            .max_utf8_buffer_length(bytes.len())
            .ok_or_else(|| TextError("a token too long to decode".to_string()))?;
        let mut output = String::with_capacity(capacity);
        let (_, read, _) = decoder.decode_to_string(&bytes, &mut output, false);
        if read != bytes.len() {
            return Err(TextError("a token was only partly decoded".to_string()));
        }
        Ok(output)
    }

    fn token_to_str(&self, token: LlamaToken, special: Special) -> Result<String, TextError> {
        let mut decoder = encoding_rs::UTF_8.new_decoder();
        self.token_to_piece(token, &mut decoder, special == Special::Tokenize, None)
    }

    fn is_eog_token(&self, token: LlamaToken) -> bool {
        self.vocab().is_eog(token)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_character_split_across_tokens_comes_out_whole() {
        // "é" is two bytes; fed one at a time the decoder keeps the first.
        let mut decoder = encoding_rs::UTF_8.new_decoder();
        let mut out = String::with_capacity(8);
        let (_, read, _) = decoder.decode_to_string(&[0xC3], &mut out, false);
        assert_eq!((read, out.as_str()), (1, ""));
        let (_, _, _) = decoder.decode_to_string(&[0xA9], &mut out, false);
        assert_eq!(out, "é");
    }
}
