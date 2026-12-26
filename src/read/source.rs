//! The asynchronous shell that the readers share.

use memory_budget::reader::{MemoryBudget, MemoryBudgetError};
use rdf_structural_model::DocumentPosition;
use tokio::io::{AsyncRead, AsyncReadExt as _};

use super::{
    parser::{Parser, Progress},
    window::Window,
};
use crate::{
    ReadError,
    options::{ReadLimits, ReadOptions},
};

/// How far reading has come.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Phase {
    /// Nothing is read.
    Ready,
    Reading,
    /// The document is complete.
    Complete,
    /// Reading failed.
    Failed,
}

/// The input, and the parser that never waits for it.
pub(super) struct Source<R> {
    pub(super) input: R,
    pub(super) window: Window,
    pub(super) parser: Parser,
    pub(super) phase: Phase,
    pub(super) error_position: Option<DocumentPosition>,
}

impl<R: AsyncRead + Unpin> Source<R> {
    pub(super) const DEFAULT_MEMORY_BUDGET: MemoryBudget = MemoryBudget::new(Window::DEFAULT_BYTES);
    pub(super) const MINIMUM_MEMORY_BUDGET: MemoryBudget = MemoryBudget::new(Window::MINIMUM_BYTES);

    pub(super) fn new(input: R, limits: ReadLimits) -> Self {
        Self {
            input,
            window: Window::new(limits.token_bytes.get()),
            parser: Parser::new(ReadOptions::new(limits)),
            phase: Phase::Ready,
            error_position: None,
        }
    }

    pub(super) fn set_memory_budget(
        &mut self,
        budget: MemoryBudget,
    ) -> Result<(), MemoryBudgetError> {
        let budget = budget.at_least(Self::MINIMUM_MEMORY_BUDGET)?;
        if self.phase == Phase::Ready {
            self.window.resize(budget.bytes());
        }
        Ok(())
    }

    /// What `run` finds next, or `None` at the end of the document. It is
    /// called again whenever there is more input.
    pub(super) async fn pull<T>(
        &mut self,
        run: impl FnMut(&mut Parser, &mut Window) -> Result<Progress<T>, ReadError>,
    ) -> Result<Option<T>, ReadError> {
        // Written out, as `is_err` costs a second look at every result.
        match self.advance(run).await {
            Ok(found) => Ok(found),
            Err(error) => {
                if self.phase != Phase::Failed {
                    self.phase = Phase::Failed;
                    self.error_position = Some(self.window.position());
                }
                Err(error)
            }
        }
    }

    async fn advance<T>(
        &mut self,
        mut run: impl FnMut(&mut Parser, &mut Window) -> Result<Progress<T>, ReadError>,
    ) -> Result<Option<T>, ReadError> {
        match self.phase {
            Phase::Complete => return Ok(None),
            Phase::Failed => return Err(ReadError::Stopped),
            Phase::Ready => {
                self.parser.begin()?;
                self.phase = Phase::Reading;
            }
            Phase::Reading => {}
        }
        loop {
            match run(&mut self.parser, &mut self.window)? {
                Progress::Item(item) => return Ok(Some(item)),
                Progress::Input => {
                    let count = self
                        .input
                        .read(self.window.room())
                        .await
                        .map_err(ReadError::Io)?;
                    self.window.filled(count);
                }
                Progress::End => {
                    self.phase = Phase::Complete;
                    return Ok(None);
                }
            }
        }
    }
}
