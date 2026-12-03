// SPDX-FileCopyrightText: 2026 Arinn contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

#include "published_state_client.h"
#include <QDBusConnection>
#include <QDBusServiceWatcher>
#include <algorithm>

namespace {
// Reads in a row that a newer change signal superseded before the result is
// shown anyway, so that a busy state still reaches the screen.
constexpr int maxSuperseded = 3;
QString key(const QString &interface, const QString &name) {
  return interface + QLatin1Char('.') + name;
}
} // namespace

PublishedStateClient::PublishedStateClient(const QString &service,
                                           Reader reader, QObject *parent)
    : QObject(parent), m_service(service), m_reader(std::move(reader)) {
  m_timer.setSingleShot(true);
  connect(&m_timer, &QTimer::timeout, this, &PublishedStateClient::refresh);
  auto watcher = new QDBusServiceWatcher(
      service, QDBusConnection::sessionBus(),
      QDBusServiceWatcher::WatchForOwnerChange, this);
  connect(watcher, &QDBusServiceWatcher::serviceOwnerChanged, this, [this] {
    ++m_epoch;
    m_reading = false;
    m_dirty = false;
    m_superseded = 0;
    m_complete = false;
    m_stale = false;
    m_error.clear();
    m_state = State::Loading;
    m_retryMs = m_firstRetryMs;
    m_timer.stop();
    emit reset();
    refresh();
  });
}

void PublishedStateClient::subscribe(const QString &path,
                                     const QString &interface,
                                     const QString &name, Filter filter) {
  m_filters.insert(key(interface, name), std::move(filter));
  QDBusConnection::sessionBus().connect(m_service, path, interface, name, this,
                                        SLOT(signalled(QDBusMessage)));
}

void PublishedStateClient::setRetryDelays(int firstMs, int maxMs) {
  m_firstRetryMs = firstMs;
  m_maxRetryMs = std::max(firstMs, maxMs);
  m_retryMs = firstMs;
}

void PublishedStateClient::setPollInterval(int ms) { m_pollMs = ms; }

void PublishedStateClient::signalled(const QDBusMessage &message) {
  const auto filter = m_filters.constFind(key(message.interface(), message.member()));
  if (filter == m_filters.cend() || (*filter && !(*filter)(message)))
    return;
  refresh();
}

void PublishedStateClient::refresh() {
  if (m_reading) {
    m_dirty = true;
    return;
  }
  m_reading = true;
  m_dirty = false;
  m_timer.stop();
  m_reader(Read{m_epoch, ++m_serial});
}

bool PublishedStateClient::current(const Read &read) const {
  return m_reading && read.epoch == m_epoch && read.serial == m_serial;
}

bool PublishedStateClient::accept(const Read &read) {
  if (!current(read))
    return false;
  m_reading = false;
  if (m_dirty && m_superseded < maxSuperseded) {
    ++m_superseded;
    QTimer::singleShot(0, this, &PublishedStateClient::refresh);
    return false;
  }
  m_superseded = 0;
  return true;
}

void PublishedStateClient::finish(bool failure) {
  emit completed();
  if (m_dirty) {
    QTimer::singleShot(0, this, &PublishedStateClient::refresh);
    return;
  }
  if (failure) {
    m_timer.start(m_retryMs);
    m_retryMs = std::min(m_retryMs * 2, m_maxRetryMs);
  } else {
    m_retryMs = m_firstRetryMs;
    m_timer.start(m_pollMs);
  }
}

void PublishedStateClient::snapshot(const Read &read, const Commit &commit,
                                    const QString &error) {
  if (!accept(read))
    return;
  commit();
  m_state = State::Ready;
  m_complete = true;
  m_stale = !error.isEmpty();
  m_error = error;
  finish(m_stale);
}

void PublishedStateClient::absent(const Read &read, const Commit &commit) {
  if (!accept(read))
    return;
  commit();
  m_state = State::Unavailable;
  m_complete = false;
  m_stale = false;
  m_error.clear();
  finish(false);
}

void PublishedStateClient::failed(const Read &read, const QString &error) {
  if (!accept(read))
    return;
  m_error = error.isEmpty() ? QStringLiteral("Internal") : error;
  if (m_complete)
    m_stale = true;
  else
    m_state = m_error == QLatin1String("Unavailable") ? State::Unavailable
                                                        : State::Error;
  finish(true);
}
