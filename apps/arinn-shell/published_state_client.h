/*
 * SPDX-FileCopyrightText: 2026 Arinn contributors
 *
 * SPDX-License-Identifier: GPL-3.0-or-later
 */

#pragma once
#include <QDBusMessage>
#include <QHash>
#include <QObject>
#include <QString>
#include <QTimer>
#include <functional>

// Drives one published state for a shell catalogue (ADR-0147,
// docs/architecture/state-synchronization.md). The catalogue supplies the
// read and the model update; this class owns the rest: change signals,
// the owner epoch, stale-reply rejection, coalescing, keeping the last
// complete snapshot on failure, retry with backoff and the fallback poll.
//
// A read is started by calling the reader with a Read ticket. The reader
// performs its D-Bus calls and ends the read with exactly one of
// snapshot(), absent() or failed(). A commit callback runs only when the
// result is accepted, so a superseded or stale read never reaches the model.
class PublishedStateClient : public QObject {
  Q_OBJECT
public:
  enum class State { Loading, Ready, Unavailable, Error };
  Q_ENUM(State)
  struct Read {
    quint64 epoch = 0;
    quint64 serial = 0;
  };
  using Reader = std::function<void(const Read &)>;
  using Commit = std::function<void()>;
  using Filter = std::function<bool(const QDBusMessage &)>;

  PublishedStateClient(const QString &service, Reader reader,
                       QObject *parent = nullptr);

  // A change signal on the session bus that asks for a read; the filter,
  // when set, decides per message.
  void subscribe(const QString &path, const QString &interface,
                 const QString &name, Filter filter = {});
  // Bounds of the retry delay after a failed read, and the fallback poll
  // interval for lost signals.
  void setRetryDelays(int firstMs, int maxMs);
  void setPollInterval(int ms);

  // True while the read is the latest one of the current epoch.
  bool current(const Read &read) const;
  // A complete snapshot. A non-empty error marks it stale: the commit kept
  // older data for a part of the state that failed to read.
  void snapshot(const Read &read, const Commit &commit,
                const QString &error = {});
  // A complete answer that there is no state to show, such as no provider.
  // The commit clears the model.
  void absent(const Read &read, const Commit &commit);
  // A failed, partial or timed-out read. The last complete snapshot stays;
  // "Unavailable" means the service could not be reached.
  void failed(const Read &read, const QString &error);

  State state() const { return m_state; }
  // The shown snapshot is older than the last read, which failed.
  bool stale() const { return m_stale; }
  // The last read's error, empty after a clean read.
  QString error() const { return m_error; }
  // Changes when the service gets a new owner; replies to commands sent in
  // an older epoch are dropped by the catalogue.
  quint64 epoch() const { return m_epoch; }
  bool reading() const { return m_reading; }

public slots:
  // Starts a read, or coalesces into one follow-up read if one is running.
  void refresh();

signals:
  // The service has a new owner: drop the model and pending work. A read
  // follows.
  void reset();
  // A read ended and was accepted or failed; state(), stale() and error()
  // describe it.
  void completed();

private slots:
  void signalled(const QDBusMessage &message);

private:
  bool accept(const Read &read);
  void finish(bool failure);

  QString m_service;
  Reader m_reader;
  QHash<QString, Filter> m_filters;
  QTimer m_timer;
  int m_firstRetryMs = 1000;
  int m_maxRetryMs = 30000;
  int m_retryMs = 1000;
  int m_pollMs = 30000;
  State m_state = State::Loading;
  QString m_error;
  quint64 m_epoch = 0;
  quint64 m_serial = 0;
  int m_superseded = 0;
  bool m_reading = false;
  bool m_dirty = false;
  bool m_complete = false;
  bool m_stale = false;
};
