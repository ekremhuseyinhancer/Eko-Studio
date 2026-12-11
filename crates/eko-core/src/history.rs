//! Geri alma / ileri alma. Her adım belgenin bir anlık görüntüsüdür; piksel
//! döşemeleri `Arc` ile paylaşıldığından yalnızca değişen döşemeler bellekte
//! ayrıca yer kaplar.

use crate::doc::Document;
use crate::limits::MAX_HISTORY;

struct Entry {
    label: String,
    doc: Document,
    key: Option<String>,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
}

impl History {
    /// `before`: değişiklikten önceki belge. `key` aynı olan ardışık işlemler
    /// (ör. kaydırıcı sürükleme) tek adımda birleştirilir.
    pub fn record(&mut self, label: &str, before: Document, key: Option<&str>) {
        if let (Some(k), Some(top)) = (key, self.undo.last()) {
            if top.key.as_deref() == Some(k) {
                self.redo.clear();
                return;
            }
        }
        self.undo.push(Entry {
            label: label.to_string(),
            doc: before,
            key: key.map(str::to_string),
        });
        if self.undo.len() > MAX_HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self, current: Document) -> Option<(Document, String)> {
        let e = self.undo.pop()?;
        let label = e.label.clone();
        self.redo.push(Entry {
            label: e.label,
            doc: current,
            key: None,
        });
        Some((e.doc, label))
    }

    pub fn redo(&mut self, current: Document) -> Option<(Document, String)> {
        let e = self.redo.pop()?;
        let label = e.label.clone();
        self.undo.push(Entry {
            label: e.label,
            doc: current,
            key: None,
        });
        Some((e.doc, label))
    }

    /// Birleştirmeyi kapat (bir sonraki aynı anahtar yeni adım açar).
    pub fn seal(&mut self) {
        if let Some(t) = self.undo.last_mut() {
            t.key = None;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|e| e.label.as_str())
    }
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|e| e.label.as_str())
    }
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
    pub fn len(&self) -> usize {
        self.undo.len()
    }
    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }
}
